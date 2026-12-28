import { afterAll, describe, expect, test } from "bun:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

const REPO_ROOT = path.resolve(import.meta.dir, "..");
const SCRIPTS = path.join(REPO_ROOT, "deploy", "scripts");
const tempRoots: string[] = [];

function makeTemp(label: string): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `moto-deploy-${label}-`));
  tempRoots.push(dir);
  return dir;
}

function run(command: string, args: string[], env: Record<string, string> = {}) {
  const inherited = Object.fromEntries(
    Object.entries(process.env).filter(([key]) => !key.startsWith("MOTO_"))
  );
  const result = Bun.spawnSync([command, ...args], {
    cwd: REPO_ROOT,
    env: { ...inherited, ...env },
    stdout: "pipe",
    stderr: "pipe",
  });
  return {
    code: result.exitCode,
    stdout: result.stdout.toString(),
    stderr: result.stderr.toString(),
  };
}

function runScript(name: string, args: string[], env: Record<string, string> = {}) {
  return run("bash", [path.join(SCRIPTS, name), ...args], env);
}

function testEnv(root: string, extra: Record<string, string> = {}) {
  const envDir = path.join(root, "etc");
  const systemdDir = path.join(root, "systemd");
  const runtimeDir = path.join(root, "run");
  return {
    MOTO_DEPLOY_ROOT: path.join(root, "opt"),
    MOTO_DEPLOY_ETC_DIR: envDir,
    MOTO_DEPLOY_SYSTEMD_DIR: systemdDir,
    MOTO_DEPLOY_RUNTIME_DIR: runtimeDir,
    MOTO_DEV_CENTER_HOST: "127.0.0.1",
    MOTO_DEV_CENTER_PORT: "3000",
    MOTO_PROJECT_ROOTS: "",
    MOTO_AGENT_STATUS_DIR: "",
    MOTO_AGENT_STATUS_GROUP: "",
    MOTO_DOCKER_ENABLED: "false",
    ...extra,
  };
}

let stubBinary: string | null = null;

function compatibleStub(): string {
  if (stubBinary) return stubBinary;
  const dir = makeTemp("stub");
  const source = path.join(dir, "stub.c");
  const binary = path.join(dir, "stub-bin");
  fs.writeFileSync(
    source,
    '#include <stdio.h>\nint main(void){ puts("moto-dev-center 0.1.0 (test)"); return 0; }\n'
  );
  const compiled = run("cc", ["-O0", "-o", binary, source]);
  if (compiled.code !== 0) {
    throw new Error(`failed to compile compatibility stub: ${compiled.stderr}`);
  }
  stubBinary = binary;
  return binary;
}

function makeStaticDir(root: string): string {
  const staticDir = path.join(root, "web-build");
  fs.mkdirSync(path.join(staticDir, "_app"), { recursive: true });
  fs.writeFileSync(path.join(staticDir, "index.html"), "<html>spa</html>");
  fs.writeFileSync(path.join(staticDir, "_app", "app.js"), "console.log('ok');");
  return staticDir;
}

interface FakeAdmin {
  bin: string;
  log: string;
  env: (root: string, extra?: Record<string, string>) => Record<string, string>;
}

function makeFakeAdmin(root: string): FakeAdmin {
  const bin = path.join(root, "fake-admin-bin");
  const log = path.join(root, "fake-admin.log");
  fs.mkdirSync(bin, { recursive: true });
  const write = (name: string, body: string) => {
    const file = path.join(bin, name);
    fs.writeFileSync(file, body);
    fs.chmodSync(file, 0o755);
  };
  write(
    "install",
    `#!/usr/bin/env bash
set -euo pipefail
args=()
skip=0
for arg in "$@"; do
  if [[ "$skip" -eq 1 ]]; then skip=0; continue; fi
  case "$arg" in
    -o|-g) skip=1 ;;
    *) args+=("$arg") ;;
  esac
done
exec /usr/bin/install "\${args[@]}"
`
  );
  write(
    "chown",
    `#!/usr/bin/env bash
echo "chown $*" >> "$FAKE_LOG"
exit 0
`
  );
  for (const name of ["groupadd", "useradd", "usermod", "groupdel", "userdel"]) {
    write(
      name,
      `#!/usr/bin/env bash
echo "${name} $*" >> "$FAKE_LOG"
exit 0
`
    );
  }
  write(
    "systemctl",
    `#!/usr/bin/env bash
set -euo pipefail
echo "systemctl $*" >> "$FAKE_LOG"
state_dir="\${FAKE_SYSTEMCTL_STATE_DIR:-$(dirname "$FAKE_LOG")/systemctl-state}"
mkdir -p "$state_dir"
cmd="\${1:-}"
shift || true
read_state() {
  local unit="$1" kind="$2" default="$3" value
  if [[ -f "$state_dir/\${unit}.\${kind}" ]]; then
    value="$(cat "$state_dir/\${unit}.\${kind}")"
  else
    value="$default"
  fi
  printf '%s' "$value"
}
fake_fail_if() {
  local var="FAKE_SYSTEMCTL_\${1}_FAIL"
  if [[ "\${!var:-0}" == "1" ]]; then
    exit 1
  fi
  local count_var="FAKE_SYSTEMCTL_\${1}_FAIL_COUNT"
  if [[ -n "\${!count_var:-}" ]]; then
    local marker="$state_dir/fail-count-\${1}" remaining
    if [[ ! -f "$marker" ]]; then
      printf '%s\n' "\${!count_var}" > "$marker"
    fi
    remaining="$(cat "$marker")"
    if [[ "$remaining" =~ ^[0-9]+$ && "$remaining" -gt 0 ]]; then
      printf '%s\n' "$((remaining - 1))" > "$marker"
      exit 1
    fi
  fi
}
unit_pid() {
  case "$1" in
    moto-dev-center-ai-usage-publisher.service)
      if [[ -n "\${FAKE_AI_USAGE_PID_SEQUENCE:-}" ]]; then
        IFS=, read -r -a pid_list <<< "$FAKE_AI_USAGE_PID_SEQUENCE"
        local counter_file="$state_dir/ai-pid-seq-index" idx=0 next
        [[ -f "$counter_file" ]] && idx="$(cat "$counter_file")"
        if (( idx >= \${#pid_list[@]} )); then idx=$((\${#pid_list[@]} - 1)); fi
        printf '%s\\n' "\${pid_list[$idx]}"
        next=$((idx + 1))
        if (( next < \${#pid_list[@]} )); then printf '%s\\n' "$next" > "$counter_file"; else printf '%s\\n' "$idx" > "$counter_file"; fi
      else
        echo "\${FAKE_AI_USAGE_PID:-7001}"
      fi
      ;;
    moto-dev-center-collector.service) echo "\${FAKE_COLLECTOR_PID:-7002}" ;;
    *) echo 7003 ;;
  esac
}
resolve_ai_env_pid() {
  if [[ -n "\${FAKE_AI_USAGE_RESTART_PID:-}" ]]; then
    echo "$FAKE_AI_USAGE_RESTART_PID"
  elif [[ -n "\${FAKE_AI_USAGE_PID_SEQUENCE:-}" ]]; then
    echo "\${FAKE_AI_USAGE_PID_SEQUENCE##*,}"
  else
    echo "\${FAKE_AI_USAGE_PID:-7001}"
  fi
}
write_proc_environ() {
  local unit="$1" mode="\${2:-normal}" pid env_file proc_root line key proc_root_cgroup
  case "$unit" in
    moto-dev-center-ai-usage-publisher.service) pid="$(resolve_ai_env_pid)"; env_file="\${MOTO_DEPLOY_ETC_DIR}/ai-usage-publisher.env" ;;
    moto-dev-center-collector.service) pid="\${FAKE_COLLECTOR_PID:-7002}"; env_file="\${MOTO_DEPLOY_ETC_DIR}/collector.env" ;;
    *) return 0 ;;
  esac
  proc_root="\${FAKE_PROC_ROOT:-\${MOTO_DEPLOY_TEST_NONROOT_ROOT}/proc}"
  mkdir -p "$proc_root/$pid"
  proc_root_cgroup="$proc_root/$pid/cgroup"
  printf '0::/system.slice/%s\\n' "$unit" > "$proc_root_cgroup"
  if [[ "$unit" == "moto-dev-center-ai-usage-publisher.service" && "\${FAKE_AI_USAGE_ENV_MISSING:-0}" == "1" ]]; then
    rm -f "$proc_root/$pid/environ"
    return 0
  fi
  : > "$proc_root/$pid/environ"
  if [[ "$unit" == "moto-dev-center-ai-usage-publisher.service" && "$mode" == "normal" && "\${FAKE_AI_USAGE_STARTUP_EMPTY_SHOWS:-0}" != "0" ]]; then
    printf '%s\\n' "\${FAKE_AI_USAGE_STARTUP_EMPTY_SHOWS}" > "$state_dir/ai-startup-empty-remaining"
    return 0
  fi
  if [[ -f "$env_file" ]]; then
    while IFS= read -r line; do
      [[ -z "$line" || "$line" == \\#* ]] && continue
      key="\${line%%=*}"
      if [[ -n "\${FAKE_AI_USAGE_ENV_MISMATCH_KEY:-}" && "$key" == "$FAKE_AI_USAGE_ENV_MISMATCH_KEY" ]]; then
        line="\${key}=\${FAKE_AI_USAGE_ENV_MISMATCH_VALUE:-mismatch}"
      fi
      printf '%s\\0' "$line" >> "$proc_root/$pid/environ"
    done < "$env_file"
  fi
}
advance_startup_env() {
  local remaining_file="$state_dir/ai-startup-empty-remaining" count
  [[ -f "$remaining_file" ]] || return 0
  count="$(cat "$remaining_file")"
  if (( count > 1 )); then
    printf '%s\\n' "$((count - 1))" > "$remaining_file"
  else
    rm -f "$remaining_file"
    write_proc_environ moto-dev-center-ai-usage-publisher.service reveal
  fi
}
if [[ "$cmd" == "show" ]]; then
  prop=""
  unit=""
  while [[ $# -gt 0 ]]; do
    case "$1" in
      -p|--property) prop="\${2:-}"; shift 2 ;;
      --value) shift ;;
      -*) shift ;;
      *) unit="$1"; shift ;;
    esac
  done
  if [[ "$prop" == "MainPID" ]]; then
    if [[ "$(read_state "$unit" active inactive)" == "active" ]]; then
      if [[ "$unit" == "moto-dev-center-ai-usage-publisher.service" ]]; then
        advance_startup_env
      fi
      echo "$(unit_pid "$unit")"
    else
      echo 0
    fi
  fi
  exit 0
fi
now=0
quiet=0
units=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --now) now=1 ;;
    --quiet) quiet=1 ;;
    -*) ;;
    *) units+=("$1") ;;
  esac
  shift
done
case "$cmd" in
  is-enabled)
    unit="\${units[0]:-}"
    value="$(read_state "$unit" enabled disabled)"
    [[ "$quiet" -eq 0 ]] && echo "$value"
    [[ "$value" == "enabled" ]]
    ;;
  is-active)
    unit="\${units[0]:-}"
    value="$(read_state "$unit" active inactive)"
    [[ "$quiet" -eq 0 ]] && echo "$value"
    [[ "$value" == "active" ]]
    ;;
  enable)
    fake_fail_if ENABLE
    for unit in "\${units[@]}"; do
      printf 'enabled\\n' > "$state_dir/\${unit}.enabled"
      if [[ "$now" -eq 1 ]]; then
        printf 'active\\n' > "$state_dir/\${unit}.active"
        write_proc_environ "$unit"
      fi
    done
    ;;
  disable)
    fake_fail_if DISABLE
    for unit in "\${units[@]}"; do
      printf 'disabled\\n' > "$state_dir/\${unit}.enabled"
      if [[ "$now" -eq 1 ]]; then printf 'inactive\\n' > "$state_dir/\${unit}.active"; fi
    done
    ;;
  start)
    fake_fail_if START
    for unit in "\${units[@]}"; do
      printf 'active\\n' > "$state_dir/\${unit}.active"
      write_proc_environ "$unit"
    done
    ;;
  stop)
    fake_fail_if STOP
    for unit in "\${units[@]}"; do printf 'inactive\\n' > "$state_dir/\${unit}.active"; done
    ;;
  restart)
    fake_fail_if RESTART
    for unit in "\${units[@]}"; do
      printf 'active\\n' > "$state_dir/\${unit}.active"
      write_proc_environ "$unit"
    done
    ;;
  daemon-reload)
    fake_fail_if DAEMON_RELOAD
    ;;
esac
`
  );
  write(
    "systemd-analyze",
    `#!/usr/bin/env bash
echo "systemd-analyze $*" >> "$FAKE_LOG"
if [[ "\${FAKE_SYSTEMD_ANALYZE_FAIL:-0}" == "1" ]]; then
  echo "simulated unit verification error: ExecStart missing" >&2
  exit 1
fi
exit 0
`
  );
  write(
    "curl",
    `#!/usr/bin/env bash
set -euo pipefail
echo "curl $*" >> "$FAKE_LOG"
state_dir="$(dirname "$FAKE_LOG")/curl-state"
mkdir -p "$state_dir"
if [[ -n "\${FAKE_CURL_HEALTH_FAIL_COUNT:-}" ]]; then
  marker="$state_dir/fail-count"
  if [[ ! -f "$marker" ]]; then
    printf '%s\\n' "\${FAKE_CURL_HEALTH_FAIL_COUNT}" > "$marker"
  fi
  remaining="$(cat "$marker")"
  if [[ "$remaining" =~ ^[0-9]+$ && "$remaining" -gt 0 ]]; then
    printf '%s\\n' "$((remaining - 1))" > "$marker"
    exit 22
  fi
fi
if [[ "\${FAKE_CURL_HEALTH_FAIL:-0}" == "1" ]]; then
  exit 22
fi
write_format=""
url=""
prev=""
for arg in "$@"; do
  if [[ "$prev" == "-w" ]]; then write_format="$arg"; fi
  if [[ "$arg" == http://* ]]; then url="$arg"; fi
  prev="$arg"
done
case "$url" in
  */api/auth/session)
    if [[ -n "$write_format" ]]; then printf '200'; else printf '{"authenticated":false}\\n'; fi
    ;;
  */api/jobs)
    jobs_enabled="$(grep '^MOTO_JOBS_ENABLED=true' "\${MOTO_DEPLOY_ETC_DIR:-/nonexistent}/api.env" 2>/dev/null || true)"
    if [[ -n "$jobs_enabled" ]]; then
      if [[ -n "$write_format" ]]; then printf '401'; else printf '{"error":"unauthorized"}\\n'; fi
    else
      if [[ -n "$write_format" ]]; then printf '503'; else printf '{"error":"jobs_disabled"}\\n'; fi
    fi
    ;;
  *) printf '{"status":"ok"}\\n' ;;
esac
`
  );
  return {
    bin,
    log,
    env: (testRoot: string, extra: Record<string, string> = {}) => ({
      ...testEnv(testRoot),
      PATH: `${bin}:${process.env.PATH ?? ""}`,
      MOTO_DEPLOY_TEST_NONROOT_ROOT: testRoot,
      FAKE_LOG: log,
      ...extra,
    }),
  };
}

function fakeLog(root: string): string {
  const log = path.join(root, "fake-admin.log");
  return fs.existsSync(log) ? fs.readFileSync(log, "utf8") : "";
}

function packageRelease(
  root: string,
  version: string,
  commit: string,
  activate = true,
  sourceRepo?: string
) {
  const env = testEnv(root);
  const args = [
    "--output-root",
    env.MOTO_DEPLOY_ROOT,
    "--api-bin",
    compatibleStub(),
    "--collector-bin",
    compatibleStub(),
    "--publisher-bin",
    compatibleStub(),
    "--docker-publisher-bin",
    compatibleStub(),
    "--ai-usage-publisher-bin",
        compatibleStub(),
    "--workspace-operator-bin",
        compatibleStub(),
    "--static-dir",
    path.join(root, "web-build"),
    "--version",
    version,
    "--git-commit",
    commit,
  ];
  if (sourceRepo) args.push("--source-repo", sourceRepo);
  if (activate) args.push("--activate");
  return runScript("package-release.sh", args);
}

function createSqliteFixture(file: string, schemaVersion: number) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const result = run("sqlite3", [file, `PRAGMA user_version = ${schemaVersion};`]);
  if (result.code !== 0) {
    throw new Error(`failed to create sqlite fixture ${file}: ${result.stderr}`);
  }
  return file;
}

function rewriteReleaseManifest(
  releaseDir: string,
  mutate: (manifest: Record<string, unknown>) => void
) {
  const manifestPath = path.join(releaseDir, "release.json");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8")) as Record<string, unknown>;
  mutate(manifest);
  fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + "\n");
  const hashed = run("bash", [
    "-c",
    `cd "$1" && { find bin share -type f -print0; printf 'release.json\\0'; if [[ -f README.md ]]; then printf 'README.md\\0'; fi; } | sort -z | xargs -0 sha256sum > SHA256SUMS`,
    "bash",
    releaseDir,
  ]);
  if (hashed.code !== 0) {
    throw new Error(`failed to update fixture SHA256SUMS: ${hashed.stderr}`);
  }
}

function makeSourceRepo(
  label: string,
  taskSchema: number,
  aiSchema: number,
  version = "0.1.0",
  jobSchema: number | string = 1
) {
  const dir = makeTemp(`source-repo-${label}`);
  fs.mkdirSync(path.join(dir, "crates", "api", "src", "tasks"), { recursive: true });
  fs.mkdirSync(path.join(dir, "crates", "api", "src", "jobs"), { recursive: true });
  fs.mkdirSync(path.join(dir, "crates", "ai-usage-publisher", "src"), { recursive: true });
  fs.writeFileSync(
    path.join(dir, "Cargo.toml"),
    `[package]\nname = "moto-dev-center"\nversion = "${version}"\n`
  );
  fs.writeFileSync(path.join(dir, "README.md"), "# Synthetic source repo fixture\n");
  fs.writeFileSync(
    path.join(dir, "crates", "api", "src", "tasks", "store.rs"),
    `pub const SCHEMA_VERSION: i64 = ${taskSchema};\n`
  );
  fs.writeFileSync(
    path.join(dir, "crates", "ai-usage-publisher", "src", "store.rs"),
    `const SCHEMA_VERSION: i64 = ${aiSchema};\n`
  );
  if (jobSchema !== null) {
    fs.writeFileSync(
      path.join(dir, "crates", "api", "src", "jobs", "store.rs"),
      `pub const SCHEMA_VERSION: i64 = ${jobSchema};\n`
    );
  }
  return dir;
}

function jobSchemaConstant(): number {
  const source = fs.readFileSync(path.join(REPO_ROOT, "crates", "api", "src", "jobs", "store.rs"), "utf8");
  const match = source.match(/^pub const SCHEMA_VERSION: i64 = ([1-9][0-9]*);/m);
  if (!match) throw new Error("missing Jobs SCHEMA_VERSION constant");
  return Number(match[1]);
}

afterAll(() => {
  while (tempRoots.length > 0) {
    const dir = tempRoots.pop();
    if (dir) fs.rmSync(dir, { recursive: true, force: true });
  }
});

describe("production packaging and compatibility", () => {
  test("derives job_schema_version from source and rejects missing/malformed Jobs schema sources", () => {
    const root = makeTemp("jobs-manifest");
    const env = testEnv(root);
    makeStaticDir(root);
    const packaged = packageRelease(root, "1.2.0", "job111");
    expect(packaged.code, `${packaged.stdout}\n${packaged.stderr}`).toBe(0);
    const releaseDir = path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.2.0-job111");
    const manifest = JSON.parse(fs.readFileSync(path.join(releaseDir, "release.json"), "utf8")) as Record<string, unknown>;
    expect(manifest.job_schema_version).toBe(jobSchemaConstant());
    expect(manifest.job_schema_existing_min_version).toBe(1);
    expect(manifest.job_schema_startup_migration_target).toBeNull();
    expect(manifest.has_job_runner).toBeUndefined();
    expect(fs.existsSync(path.join(releaseDir, "bin", "moto-job-runner"))).toBe(false);
    expect(fs.readFileSync(path.join(releaseDir, "SHA256SUMS"), "utf8")).toContain("  release.json\n");

    const malformed = makeSourceRepo("jobs-malformed", 1, 1, "0.1.0", "0");
    const badZero = packageRelease(makeTemp("jobs-zero"), "1.2.1", "job222", false, malformed);
    expect(badZero.code).not.toBe(0);
    expect(badZero.stderr).toContain("invalid job schema version constant");

    const missing = makeSourceRepo("jobs-missing", 1, 1, "0.1.0", null);
    const badMissing = packageRelease(makeTemp("jobs-absent"), "1.2.2", "job333", false, missing);
    expect(badMissing.code).not.toBe(0);
    expect(badMissing.stderr).toContain("missing job schema source file");
  });

  test("packages root-owned-intent releases with checksums and atomic rollback retention", () => {
    const root = makeTemp("package");
    const env = testEnv(root);
    makeStaticDir(root);

    const first = packageRelease(root, "1.0.0", "aaa111");
    expect(first.code).toBe(0);
    const release1 = path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-aaa111");
    expect(fs.existsSync(path.join(release1, "bin", "moto-dev-center-api"))).toBe(true);
    expect(fs.existsSync(path.join(release1, "bin", "moto-collector"))).toBe(true);
    expect(fs.existsSync(path.join(release1, "share", "web", "index.html"))).toBe(true);
    expect(fs.existsSync(path.join(release1, "release.json"))).toBe(true);
    expect(fs.existsSync(path.join(release1, "SHA256SUMS"))).toBe(true);
    const manifest = JSON.parse(
      fs.readFileSync(path.join(release1, "release.json"), "utf8")
    ) as Record<string, unknown>;
    expect(manifest.version).toBe("1.0.0");
    expect(manifest.compatibility_verified).toBe(true);
    const verify = Bun.spawnSync(["sha256sum", "-c", "--status", "SHA256SUMS"], {
      cwd: release1,
    });
    expect(verify.exitCode).toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(
      "releases/1.0.0-aaa111"
    );

    const second = packageRelease(root, "2.0.0", "bbb222");
    expect(second.code).toBe(0);
    expect(fs.existsSync(release1)).toBe(true);
    expect(
      fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))
    ).toBe("releases/2.0.0-bbb222");

    const status = runScript("deploy-production.sh", ["status"], env);
    expect(status.code).toBe(0);
    expect(status.stdout).toContain("current_release=");
    expect(status.stdout).toContain("releases/2.0.0-bbb222");

    const validation = runScript("deploy-production.sh", ["validate"], env);
    expect(validation.code).toBe(0);
    expect(validation.stdout).toContain("configuration validation passed");
  });

  test("rejects incompatible binaries before changing the active release", () => {
    const root = makeTemp("incompatible");
    const env = testEnv(root);
    makeStaticDir(root);
    expect(packageRelease(root, "1.0.0", "aaa111").code).toBe(0);

    const fakeBin = path.join(root, "fake-bin");
    fs.writeFileSync(fakeBin, "#!/bin/sh\necho 'moto-dev-center fake'\n");
    fs.chmodSync(fakeBin, 0o755);
    const result = runScript("package-release.sh", [
      "--output-root",
      env.MOTO_DEPLOY_ROOT,
      "--api-bin",
      fakeBin,
      "--collector-bin",
      compatibleStub(),
      "--publisher-bin",
      compatibleStub(),
      "--docker-publisher-bin",
      compatibleStub(),
      "--ai-usage-publisher-bin",
            compatibleStub(),
      "--workspace-operator-bin",
            compatibleStub(),
      "--static-dir",
      path.join(root, "web-build"),
      "--version",
      "9.9.9",
      "--git-commit",
      "bad",
      "--activate",
    ]);
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("not an ELF");
    expect(
      fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))
    ).toBe("releases/1.0.0-aaa111");
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "releases", "9.9.9-bad"))).toBe(
      false
    );
    const staging = fs
      .readdirSync(path.join(env.MOTO_DEPLOY_ROOT, "releases"))
      .filter((name) => name.startsWith(".staging"));
    expect(staging).toEqual([]);
  });

  test("rejects symlinks in static assets and unsafe release paths", () => {
    const root = makeTemp("static-symlink");
    const env = testEnv(root);
    makeStaticDir(root);
    const outside = path.join(root, "outside-secret.txt");
    fs.writeFileSync(outside, "do-not-copy");
    fs.symlinkSync(outside, path.join(root, "web-build", "leak.txt"));
    const result = runScript("package-release.sh", [
      "--output-root",
      env.MOTO_DEPLOY_ROOT,
      "--api-bin",
      compatibleStub(),
      "--collector-bin",
      compatibleStub(),
      "--publisher-bin",
      compatibleStub(),
      "--docker-publisher-bin",
      compatibleStub(),
      "--ai-usage-publisher-bin",
            compatibleStub(),
      "--workspace-operator-bin",
            compatibleStub(),
      "--static-dir",
      path.join(root, "web-build"),
      "--version",
      "1.0.0",
      "--git-commit",
      "sym",
      "--activate"
    ]);
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("must not contain symlinks");
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(false);
  });

  test("rejects symlinked/unsafe deployment config and missing loopback guard", () => {
    const root = makeTemp("deploy-config-safety");
    const env = testEnv(root);
    makeStaticDir(root);
    expect(packageRelease(root, "1.0.0", "aaa111").code).toBe(0);

    const currentLink = path.join(env.MOTO_DEPLOY_ROOT, "current");
    fs.unlinkSync(currentLink);
    fs.symlinkSync("../outside", currentLink);
    const badCurrent = packageRelease(root, "2.0.0", "bbb222");
    expect(badCurrent.code).not.toBe(0);
    expect(badCurrent.stderr).toContain("current release symlink");
    fs.unlinkSync(currentLink);
    fs.symlinkSync("releases/1.0.0-aaa111", currentLink);

    fs.mkdirSync(env.MOTO_DEPLOY_ETC_DIR, { recursive: true });
    const apiEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env");
    fs.writeFileSync(path.join(root, "outside-api.env"), "MOTO_DEV_CENTER_HOST=127.0.0.1\n");
    fs.symlinkSync(path.join(root, "outside-api.env"), apiEnvPath);
    const symlinkEnv = runScript("deploy-production.sh", ["validate"], env);
    expect(symlinkEnv.code).not.toBe(0);
    expect(symlinkEnv.stderr).toContain("symlink");

    fs.unlinkSync(apiEnvPath);
    fs.writeFileSync(
      apiEnvPath,
      [
        "MOTO_DEV_CENTER_HOST=127.0.0.1",
        "MOTO_DEV_CENTER_PORT=3000",
        `MOTO_DEV_CENTER_STATIC_DIR=${env.MOTO_DEPLOY_ROOT}/current/share/web`,
        `MOTO_COLLECTOR_SOCKET=${env.MOTO_DEPLOY_RUNTIME_DIR}/collector.sock`
      ].join("\n") + "\n"
    );
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"),
      [
        `MOTO_COLLECTOR_SOCKET=${env.MOTO_DEPLOY_RUNTIME_DIR}/collector.sock`,
        "MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector",
        "MOTO_COLLECTOR_SOCKET_MODE=0660",
        "MOTO_DOCKER_ENABLED=false"
      ].join("\n") + "\n"
    );
    const missingGuard = runScript("deploy-production.sh", ["validate"], env);
    expect(missingGuard.code).not.toBe(0);
    expect(missingGuard.stderr).toContain("MOTO_DEV_CENTER_REQUIRE_LOOPBACK");
  });

  test("refuses non-loopback production configuration", () => {
    const root = makeTemp("loopback");
    const env = testEnv(root);
    makeStaticDir(root);
    expect(packageRelease(root, "1.0.0", "aaa111").code).toBe(0);
    fs.mkdirSync(env.MOTO_DEPLOY_ETC_DIR, { recursive: true });
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"),
      [
        "MOTO_DEV_CENTER_HOST=0.0.0.0",
        "MOTO_DEV_CENTER_PORT=3000",
        `MOTO_DEV_CENTER_STATIC_DIR=${env.MOTO_DEPLOY_ROOT}/current/share/web`,
        `MOTO_COLLECTOR_SOCKET=${env.MOTO_DEPLOY_RUNTIME_DIR}/collector.sock`,
      ].join("\n") + "\n"
    );
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"),
      [
        `MOTO_COLLECTOR_SOCKET=${env.MOTO_DEPLOY_RUNTIME_DIR}/collector.sock`,
        "MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector",
        "MOTO_COLLECTOR_SOCKET_MODE=0660",
        "MOTO_DOCKER_ENABLED=false",
      ].join("\n") + "\n"
    );
    const result = runScript("deploy-production.sh", ["validate"], env);
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("loopback only");
  });

  test("dry-run install previews without changing systemd or env files", () => {
    const root = makeTemp("dryrun");
    const env = testEnv(root);
    makeStaticDir(root);
    expect(packageRelease(root, "1.0.0", "aaa111").code).toBe(0);
    const result = runScript(
      "deploy-production.sh",
      ["install", "--dry-run", "--release", "1.0.0-aaa111"],
      env
    );
    expect(result.code).toBe(0);
    expect(result.stdout).toContain("[dry-run]");
    expect(result.stdout).toContain("system-monitoring-only");
    expect(result.stdout).toContain("[dry-run] groupadd --system moto-dev-center-api");
    expect(fs.existsSync(env.MOTO_DEPLOY_SYSTEMD_DIR)).toBe(false);
    expect(fs.existsSync(env.MOTO_DEPLOY_ETC_DIR)).toBe(false);
    expect(
      fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))
    ).toBe("releases/1.0.0-aaa111");
  });

  test("rejects Docker enablement and previews safe rollback", () => {
    const root = makeTemp("docker-policy");
    const env = testEnv(root);
    makeStaticDir(root);
    expect(packageRelease(root, "1.0.0", "aaa111").code).toBe(0);
    expect(packageRelease(root, "2.0.0", "bbb222").code).toBe(0);

    const rollback = runScript(
      "deploy-production.sh",
      ["rollback", "--dry-run", "--release", "1.0.0-aaa111"],
      env
    );
    expect(rollback.code).toBe(0);
    expect(rollback.stdout).toContain("[dry-run]");
    expect(
      fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))
    ).toBe("releases/2.0.0-bbb222");

    fs.mkdirSync(env.MOTO_DEPLOY_ETC_DIR, { recursive: true });
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"),
      [
        "MOTO_DEV_CENTER_HOST=127.0.0.1",
        "MOTO_DEV_CENTER_PORT=3000",
        "MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true",
        `MOTO_DEV_CENTER_STATIC_DIR=${env.MOTO_DEPLOY_ROOT}/current/share/web`,
        `MOTO_COLLECTOR_SOCKET=${env.MOTO_DEPLOY_RUNTIME_DIR}/collector.sock`,
      ].join("\n") + "\n"
    );
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"),
      [
        `MOTO_COLLECTOR_SOCKET=${env.MOTO_DEPLOY_RUNTIME_DIR}/collector.sock`,
        "MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector",
        "MOTO_COLLECTOR_SOCKET_MODE=0660",
        "MOTO_DOCKER_ENABLED=true",
      ].join("\n") + "\n"
    );
    const rejected = runScript("deploy-production.sh", ["validate"], env);
    expect(rejected.code).not.toBe(0);
    expect(rejected.stderr).toContain("MOTO_DOCKER_ENABLED");
  });
});

describe("root compatibility self-check identity", () => {
  const currentUser = run("id", ["-un"]).stdout.trim() || os.userInfo().username;
  const currentUid = process.getuid?.() ?? 0;
  const currentGid = process.getgid?.() ?? 0;

  function makeFakeRootCompat(root: string, options: { runuser?: boolean } = {}) {
    const bin = path.join(root, "compat-root-bin");
    const log = path.join(root, "compat-root.log");
    fs.mkdirSync(bin, { recursive: true });
    const write = (name: string, body: string) => {
      const file = path.join(bin, name);
      fs.writeFileSync(file, body);
      fs.chmodSync(file, 0o755);
    };
    write(
      "id",
      `#!/usr/bin/env bash
set -euo pipefail
if [[ "\${1:-}" == "-u" ]]; then
  if [[ $# -eq 1 ]]; then echo 0; exit 0; fi
  target="\${@: -1}"
  case "$target" in
    root) echo 0 ;;
    nobody) echo 65534 ;;
    "${currentUser}") echo ${currentUid} ;;
    *) exec /usr/bin/id "$@" ;;
  esac
  exit 0
fi
if [[ "\${1:-}" == "-g" && $# -ge 2 && "\${@: -1}" == "${currentUser}" ]]; then
  echo ${currentGid}
  exit 0
fi
exec /usr/bin/id "$@"
`
    );
    if (options.runuser !== false) {
      write(
        "runuser",
        `#!/usr/bin/env bash
set -euo pipefail
user=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    -u) user="\${2:-}"; shift 2 ;;
    --) shift; break ;;
    *) shift ;;
  esac
done
echo "runuser $user" >> "$FAKE_COMPAT_LOG"
if [[ "$user" == "nobody" || "$user" == "root" || -z "$user" ]]; then
  echo "simulated inability to run compatibility check as $user" >&2
  exit 1
fi
exec "$@"
`
      );
    }
    write(
      "setpriv",
      `#!/usr/bin/env bash
set -euo pipefail
echo "setpriv $*" >> "$FAKE_COMPAT_LOG"
while [[ $# -gt 0 ]]; do
  if [[ "$1" == "--" ]]; then shift; break; fi
  shift
done
exec "$@"
`
    );
    return { bin, log };
  }

  function makePrivateBinary(root: string): string {
    const privateDir = path.join(root, "private");
    fs.mkdirSync(privateDir, { mode: 0o700 });
    const binary = path.join(privateDir, "moto-dev-center-api");
    fs.copyFileSync(compatibleStub(), binary);
    fs.chmodSync(binary, 0o755);
    return binary;
  }

  test("runs root self-check as the invoking unprivileged user for private artifacts", () => {
    const root = makeTemp("compat-root-sudo");
    const binary = makePrivateBinary(root);
    const fake = makeFakeRootCompat(root);
    const result = runScript("check-binary-compat.sh", [binary], {
      PATH: `${fake.bin}:${process.env.PATH ?? ""}`,
      FAKE_COMPAT_LOG: fake.log,
      SUDO_USER: currentUser,
      SUDO_UID: String(currentUid),
      SUDO_GID: String(currentGid),
    });
    expect(result.code, `${result.stdout}\n${result.stderr}`).toBe(0);
    expect(result.stdout).toContain("compatible:");
    const log = fs.readFileSync(fake.log, "utf8");
    expect(log).toContain(`runuser ${currentUser}`);
    expect(log).not.toContain("runuser nobody");
  }, 30000);

  test("falls back to the artifact owner rather than nobody when no sudo user is set", () => {
    const root = makeTemp("compat-root-owner");
    const binary = makePrivateBinary(root);
    const fake = makeFakeRootCompat(root);
    const result = runScript("check-binary-compat.sh", [binary], {
      PATH: `${fake.bin}:${process.env.PATH ?? ""}`,
      FAKE_COMPAT_LOG: fake.log,
      SUDO_USER: "",
      SUDO_UID: "",
      SUDO_GID: "",
    });
    expect(result.code, `${result.stdout}\n${result.stderr}`).toBe(0);
    const log = fs.readFileSync(fake.log, "utf8");
    expect(log).toContain(`runuser ${currentUser}`);
    expect(log).not.toContain("runuser nobody");
  }, 30000);

  test("setpriv fallback uses the selected unprivileged uid and group, not hardcoded nobody", () => {
    const root = makeTemp("compat-root-setpriv");
    const binary = makePrivateBinary(root);
    const fake = makeFakeRootCompat(root, { runuser: false });
    const result = runScript("check-binary-compat.sh", [binary], {
      PATH: `${fake.bin}:/usr/bin:/bin`,
      FAKE_COMPAT_LOG: fake.log,
      SUDO_USER: currentUser,
      SUDO_UID: String(currentUid),
      SUDO_GID: String(currentGid),
    });
    expect(result.code, `${result.stdout}\n${result.stderr}`).toBe(0);
    const log = fs.readFileSync(fake.log, "utf8");
    expect(log).toContain(`--reuid=${currentUid}`);
    expect(log).toContain(`--regid=${currentGid}`);
    expect(log).not.toContain("--reuid=65534");
  }, 30000);
});

describe("system-monitoring-only initial config and explicit opt-in", () => {
  test("initial install leaves project roots and Pi bridge unconfigured", () => {
    const root = makeTemp("initial-system-only");
    const env = testEnv(root, {
      MOTO_PROJECT_ROOTS: "/home/moto/projects",
      MOTO_AGENT_STATUS_DIR: "/home/moto/.local/state/moto-dev-center/agent-status",
      MOTO_AGENT_STATUS_GROUP: "1234",
      MOTO_DOCKER_ENABLED: "true"
    });
    makeStaticDir(root);
    expect(packageRelease(root, "1.0.0", "aaa111").code).toBe(0);
    const result = runScript(
      "deploy-production.sh",
      ["install", "--dry-run", "--release", "1.0.0-aaa111"],
      env
    );
    expect(result.code).toBe(0);
    expect(result.stdout).toContain("system-monitoring-only");
    expect(result.stdout).not.toContain("ProtectHome=tmpfs");
  });

  test("source-root install dry-run copies root-owned release into deploy root", () => {
    const root = makeTemp("source-root-install");
    const artifact = makeTemp("source-root-artifact");
    makeStaticDir(root);
    makeStaticDir(artifact);
    const artifactEnv = testEnv(artifact);
    expect(packageRelease(artifact, "1.0.0", "abc123").code).toBe(0);
    const env = testEnv(root);
    const result = runScript(
      "deploy-production.sh",
      [
        "install",
        "--dry-run",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-abc123",
        "--no-start"
      ],
      env
    );
    expect(result.code).toBe(0);
    expect(result.stdout).toContain("copy ");
    expect(result.stdout).toContain("root-owned into");
    expect(result.stdout).toContain("moto-dev-center-api");
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "releases"))).toBe(false);
  });

  test("later project/bridge opt-in uses read-only systemd binds and rejects Docker", () => {
    const root = makeTemp("opt-in");
    const homeWork = fs.mkdtempSync(path.join(os.homedir(), "moto-deploy-opt-in-"));
    tempRoots.push(homeWork);
    const env = testEnv(root);
    const projectRoot = path.join(homeWork, "projects");
    const bridge = path.join(homeWork, "bridge");
    fs.mkdirSync(projectRoot, { recursive: true });
    fs.mkdirSync(bridge, { recursive: true });
    const group = run("id", ["-gn"]).stdout.trim();
    const gid = run("id", ["-g"]).stdout.trim();
    fs.chmodSync(bridge, 0o750);
    makeStaticDir(root);
    expect(packageRelease(root, "1.0.0", "aaa111").code).toBe(0);
    fs.mkdirSync(env.MOTO_DEPLOY_ETC_DIR, { recursive: true });
    const apiEnv = path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env");
    const collectorEnv = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    fs.writeFileSync(
      apiEnv,
      [
        "MOTO_DEV_CENTER_HOST=127.0.0.1",
        "MOTO_DEV_CENTER_PORT=3000",
        "MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true",
        `MOTO_DEV_CENTER_STATIC_DIR=${env.MOTO_DEPLOY_ROOT}/current/share/web`,
        `MOTO_COLLECTOR_SOCKET=${env.MOTO_DEPLOY_RUNTIME_DIR}/collector.sock`
      ].join("\n") + "\n"
    );
    fs.writeFileSync(
      collectorEnv,
      [
        `MOTO_COLLECTOR_SOCKET=${env.MOTO_DEPLOY_RUNTIME_DIR}/collector.sock`,
        "MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector",
        "MOTO_COLLECTOR_SOCKET_MODE=0660",
        "MOTO_PROJECT_ROOTS=",
        "MOTO_GITLAB_HOSTS=",
        "MOTO_AGENT_STATUS_DIR=",
        "MOTO_AGENT_STATUS_GROUP=",
        "MOTO_SYSTEM_MOUNTS=/",
        "MOTO_DOCKER_ENABLED=false"
      ].join("\n") + "\n"
    );

    const projectOptIn = runScript(
      "deploy-production.sh",
      ["configure", "--dry-run", "--project-roots", projectRoot],
      env
    );
    expect(projectOptIn.code).toBe(0);
    expect(projectOptIn.stdout).toContain(`BindReadOnlyPaths for: ${projectRoot}`);
    expect(projectOptIn.stdout).toContain("ProtectHome=tmpfs");
    expect(projectOptIn.stdout).not.toMatch(/setfacl|chmod .*\/home/);

    const bridgeOptIn = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--dry-run",
        "--agent-status-dir",
        bridge,
        "--agent-status-group",
        gid
      ],
      env
    );
    expect(bridgeOptIn.code).toBe(0);
    expect(bridgeOptIn.stdout).toContain(`BindReadOnlyPaths for: ${bridge}`);
    expect(bridgeOptIn.stdout).toContain("ProtectHome=tmpfs");

    const docker = runScript(
      "deploy-production.sh",
      ["configure", "--enable-docker"],
      env
    );
    expect(docker.code).not.toBe(0);
    expect(docker.stderr).toContain("Docker opt-in is not supported");
    expect(group.length).toBeGreaterThan(0);
  });
});

describe("systemd fresh installation and recovery", () => {
  test("fresh source-root install with --no-start installs files/accounts without systemctl", () => {
    const root = makeTemp("fresh-install");
    const sourceRoot = makeTemp("fresh-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    const sourceEnv = testEnv(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "aaa111").code).toBe(0);
    const env = admin.env(root);
    const result = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        sourceEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-aaa111",
        "--no-start"
      ],
      env
    );
    expect(result.code).toBe(0);
    expect(result.stdout).toContain("system-monitoring-only");
    const opt = env.MOTO_DEPLOY_ROOT;
    const releaseDir = path.join(opt, "releases", "1.0.0-aaa111");
    expect(fs.existsSync(path.join(releaseDir, "bin", "moto-dev-center-api"))).toBe(true);
    expect(fs.existsSync(path.join(releaseDir, "bin", "moto-collector"))).toBe(true);
    expect(fs.existsSync(path.join(releaseDir, "share", "web", "index.html"))).toBe(true);
    expect(fs.readlinkSync(path.join(opt, "current"))).toBe("releases/1.0.0-aaa111");
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"))).toBe(true);
    const collectorEnv = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"),
      "utf8"
    );
    expect(collectorEnv).toContain("MOTO_PROJECT_ROOTS=\n");
    expect(collectorEnv).toContain("MOTO_AGENT_STATUS_DIR=\n");
    expect(collectorEnv).toContain("MOTO_DOCKER_ENABLED=false");
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-api.service"))).toBe(true);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"))).toBe(true);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_RUNTIME_DIR))).toBe(true);
    expect(fs.statSync(env.MOTO_DEPLOY_RUNTIME_DIR).mode & 0o777).toBe(0o750);
    const log = fakeLog(root);
    expect(log).toContain("chown -R 0:0");
    expect(log).toContain("groupadd --system moto-dev-center-collector");
    expect(log).toContain("groupadd --system moto-dev-center-agent-status");
    expect(log).toContain("groupadd --system moto-dev-center-api");
    expect(log).toContain("useradd --system");
    expect(log).toContain("moto-dev-center-collector");
    expect(log).toContain("moto-dev-center-api");
    expect(log).toContain("systemd-analyze verify");
    expect(log).not.toContain("systemctl ");
  });

  test("failed unit verification rolls back fresh installation without suppressing errors", () => {
    const root = makeTemp("failed-install");
    const sourceRoot = makeTemp("failed-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    const sourceEnv = testEnv(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "aaa111").code).toBe(0);
    const env = admin.env(root, { FAKE_SYSTEMD_ANALYZE_FAIL: "1" });
    const result = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        sourceEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-aaa111",
        "--no-start"
      ],
      env
    );
    expect(result.code).not.toBe(0);
    expect(`${result.stdout}\n${result.stderr}`).toContain("simulated unit verification error");
    expect(result.stderr).toContain("rolling back");
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-aaa111"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-api.service"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-ai-usage-publisher.service"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "ai-usage-publisher.env"))).toBe(false);
    expect(fs.existsSync(env.MOTO_DEPLOY_RUNTIME_DIR)).toBe(false);
    expect(fs.existsSync(path.join(root, "moto-dev-center-ai-usage"))).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "credentials"))).toBe(false);
    const log = fakeLog(root);
    expect(log).toContain("systemd-analyze verify");
    expect(log).toContain("userdel moto-dev-center-api");
    expect(log).toContain("groupdel moto-dev-center-api");
    expect(log).toContain("userdel moto-dev-center-ai-usage");
    expect(log).toContain("groupdel moto-dev-center-ai-usage");
    expect(log).toContain("groupdel moto-dev-center-ai-usage-local");
    expect(log).toContain("groupdel moto-dev-center-ai-usage-creds");
  });

  test("--no-start is honored while normal install invokes systemctl enable/start", () => {
    const root = makeTemp("no-start-control");
    const sourceRoot = makeTemp("no-start-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    const sourceEnv = testEnv(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "aaa111").code).toBe(0);
    const env = admin.env(root);
    const result = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        sourceEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-aaa111"
      ],
      env
    );
    expect(result.code).toBe(0);
    const log = fakeLog(root);
    expect(log).toContain("systemctl daemon-reload");
    expect(log).toContain("systemctl enable --now moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service");
  });
});

describe("least-privilege access helper", () => {
  test("plans narrow ACLs and bridge permissions without broad home grants", () => {
    const root = makeTemp("access");
    const projectRoot = path.join(root, "projects");
    const bridge = path.join(root, "bridge");
    fs.mkdirSync(projectRoot, { recursive: true });
    fs.mkdirSync(bridge, { recursive: true });
    const group = run("id", ["-gn"]).stdout.trim();
    const user = run("id", ["-un"]).stdout.trim();

    fs.mkdirSync(path.join(projectRoot, "repo", ".git"), { recursive: true });
    fs.mkdirSync(path.join(projectRoot, "repo", "openspec", "changes", "c1"), {
      recursive: true
    });
    fs.writeFileSync(path.join(projectRoot, "repo", ".git", "HEAD"), "ref: refs/heads/main\n");
    fs.writeFileSync(path.join(projectRoot, "repo", ".env"), "SECRET=do-not-read\n");
    fs.writeFileSync(
      path.join(projectRoot, "repo", "openspec", "changes", "c1", "tasks.md"),
      "- [ ] task\n"
    );

    const plan = runScript("access-manage.sh", [
      "plan",
      "--root",
      projectRoot,
      "--bridge",
      bridge,
      "--collector-user",
      "moto-dev-center-collector",
      "--bridge-group",
      group,
      "--human-user",
      user,
    ]);
    expect(plan.code).toBe(0);
    expect(plan.stdout).toContain("working-tree directories: list/traverse only");
    expect(plan.stdout).toContain(".git");
    expect(plan.stdout).toContain("tasks.md");
    expect(plan.stdout).toContain("chmod 0750");
    expect(plan.stdout).toContain("chmod 0640");
    expect(plan.stdout).not.toMatch(/setfacl -R -m .*:rX/);
    expect(plan.stdout).not.toMatch(/setfacl -R -d/);
    expect(plan.stdout).not.toMatch(/setfacl[^\n]*\.env/);
    expect(plan.stdout).not.toMatch(/setfacl[^\n]*-d -m/);

    const revoke = runScript("access-manage.sh", [
      "plan-revoke",
      "--root",
      projectRoot,
      "--bridge",
      bridge,
      "--collector-user",
      "moto-dev-center-collector",
      "--bridge-group",
      group,
      "--human-user",
      user,
    ]);
    expect(revoke.code).toBe(0);
    expect(revoke.stdout).toContain("setfacl -x u:moto-dev-center-collector");
    expect(revoke.stdout).toContain(`usermod -rG ${group} moto-dev-center-collector`);
    expect(revoke.stdout).not.toMatch(/setfacl -R -m/);

    const broad = runScript("access-manage.sh", ["plan", "--root", "/home", "--human-user", user]);
    expect(broad.code).not.toBe(0);
    expect(broad.stderr).toContain("broad root");
  });

  test("verification rejects broad legacy file read ACLs and default ACLs", () => {
    const root = makeTemp("acl-verify");
    const projectRoot = path.join(root, "projects");
    const repo = path.join(projectRoot, "repo");
    fs.mkdirSync(path.join(repo, ".git"), { recursive: true });
    fs.mkdirSync(path.join(repo, "openspec", "changes", "c1"), { recursive: true });
    fs.writeFileSync(path.join(repo, ".git", "HEAD"), "ref: refs/heads/main\n");
    fs.writeFileSync(path.join(repo, ".env"), "SECRET=no\n");
    fs.chmodSync(path.join(repo, ".env"), 0o600);
    fs.writeFileSync(path.join(repo, "openspec", "changes", "c1", "tasks.md"), "- [ ]\n");
    fs.chmodSync(root, 0o755);
    const fakeBin = path.join(root, "bin");
    fs.mkdirSync(fakeBin);
    const fakeGetfacl = path.join(fakeBin, "getfacl");
    fs.writeFileSync(
      fakeGetfacl,
      `#!/usr/bin/env bash
set -euo pipefail
is_default=0
for arg in "$@"; do
  if [[ "$arg" == "-d" ]]; then is_default=1; fi
done
path="\${@: -1}"
if [[ "$path" == "\${FAKE_PROJECT_ROOT}" || "$path" == "\${FAKE_PROJECT_ROOT}"/* ]]; then
  if [[ -d "$path" ]]; then
    if [[ "$is_default" -eq 1 ]]; then
      if [[ "\${FAKE_DEFAULT_ACL:-0}" == "1" && "$path" == "\${FAKE_PROJECT_ROOT}" ]]; then
        echo "default:user:moto-dev-center-collector:r-x"
      fi
    else
      echo "user:moto-dev-center-collector:r-x"
    fi
  elif [[ "$path" == "\${FAKE_BAD_FILE:-}" ]]; then
    echo "user:moto-dev-center-collector:r--"
  elif [[ "$path" == *"/.git/"* || "$path" == *"/openspec/changes/c1/tasks.md" ]]; then
    echo "user:moto-dev-center-collector:r--"
  fi
fi
`
    );
    fs.chmodSync(fakeGetfacl, 0o755);
    const user = run("id", ["-un"]).stdout.trim();
    const baseEnv = {
      PATH: `${fakeBin}:${process.env.PATH ?? ""}`,
      FAKE_PROJECT_ROOT: projectRoot,
      FAKE_BAD_FILE: "",
      FAKE_DEFAULT_ACL: "0"
    };
    const args = [
      "verify",
      "--root",
      projectRoot,
      "--collector-user",
      "moto-dev-center-collector",
      "--human-user",
      user,
      "--denied",
      path.join(root, "not-present")
    ];
    const ok = runScript("access-manage.sh", args, baseEnv);
    expect(ok.code).toBe(0);
    expect(ok.stdout).toContain("access verification passed");

    const defaultAcl = runScript("access-manage.sh", args, {
      ...baseEnv,
      FAKE_DEFAULT_ACL: "1"
    });
    expect(defaultAcl.code).not.toBe(0);
    expect(defaultAcl.stderr).toContain("default ACL");

    const broadFile = runScript("access-manage.sh", args, {
      ...baseEnv,
      FAKE_BAD_FILE: path.join(repo, ".env")
    });
    expect(broadFile.code).not.toBe(0);
    expect(broadFile.stderr).toContain("effective read access");

    fs.chmodSync(path.join(repo, ".env"), 0o644);
    const worldReadable = runScript("access-manage.sh", args, baseEnv);
    expect(worldReadable.code).not.toBe(0);
    expect(worldReadable.stderr).toContain("effective read access");
    expect(worldReadable.stderr).toContain("not metadata-isolated");

    const accepted = runScript("access-manage.sh", [...args, "--accept-effective-read-risk"], baseEnv);
    expect(accepted.code).toBe(0);
    expect(accepted.stderr).toContain("risk accepted");
  });

  test("verifies scoped bridge permissions and detects unsafe records", () => {
    const root = makeTemp("access-verify");
    const bridge = path.join(root, "bridge");
    fs.mkdirSync(bridge, { recursive: true });
    fs.chmodSync(bridge, 0o750);
    const record = path.join(bridge, "pi-record.json");
    fs.writeFileSync(record, "{}");
    fs.chmodSync(record, 0o640);
    const group = run("id", ["-gn"]).stdout.trim();
    const user = run("id", ["-un"]).stdout.trim();
    const denied = path.join(root, "not-present");

    const args = [
      "verify",
      "--bridge",
      bridge,
      "--collector-user",
      user,
      "--bridge-group",
      group,
      "--human-user",
      user,
      "--denied",
      denied,
    ];
    const ok = runScript("access-manage.sh", args);
    expect(ok.code).toBe(0);
    expect(ok.stdout).toContain("access verification passed");

    fs.chmodSync(record, 0o644);
    const bad = runScript("access-manage.sh", args);
    expect(bad.code).not.toBe(0);
    expect(bad.stderr).toContain("bridge record");

    fs.chmodSync(record, 0o640);
    const ownedDenied = path.join(root, "denied-owned");
    fs.mkdirSync(ownedDenied);
    const deniedFailure = runScript("access-manage.sh", [
      "verify",
      "--bridge",
      bridge,
      "--collector-user",
      user,
      "--bridge-group",
      group,
      "--human-user",
      user,
      "--denied",
      ownedDenied,
    ]);
    expect(deniedFailure.code).not.toBe(0);
    expect(deniedFailure.stderr).toContain("owned by collector");
  });
});

describe("systemd and Docker isolation assets", () => {
  test("hardened units and env examples enforce isolation defaults", () => {
    const collectorUnit = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/systemd/moto-dev-center-collector.service"),
      "utf8"
    );
    const apiUnit = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/systemd/moto-dev-center-api.service"),
      "utf8"
    );
    const collectorEnv = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/systemd/collector.env.example"),
      "utf8"
    );
    const apiEnv = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/systemd/api.env.example"),
      "utf8"
    );
    const dockerUnit = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/systemd/moto-dev-center-docker-publisher.service"),
      "utf8"
    );
    const dockerEnv = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/systemd/docker-publisher.env.example"),
      "utf8"
    );

    for (const unit of [collectorUnit, apiUnit]) {
      expect(unit).toContain("NoNewPrivileges=yes");
      expect(unit).toContain("ProtectSystem=strict");
      expect(unit).toContain("PrivateTmp=yes");
      expect(unit).toContain("StandardOutput=journal");
      expect(unit).toContain("Restart=on-failure");
      expect(unit).toContain("WantedBy=multi-user.target");
      expect(unit).not.toContain("docker.sock");
      expect(unit).not.toMatch(/SupplementaryGroups=.*docker/);
      expect(unit).not.toMatch(/^Group=docker/m);
    }
    expect(collectorUnit).toContain("RuntimeDirectory=moto-dev-center");
    expect(collectorUnit).toContain("RuntimeDirectoryMode=0750");
    expect(collectorUnit).not.toContain("RuntimeDirectoryGroup=");
    const unitSection = collectorUnit.split("[Service]")[0] ?? "";
    const serviceSection = collectorUnit.split("[Service]")[1] ?? "";
    expect(unitSection).toContain("StartLimitIntervalSec=60s");
    expect(unitSection).toContain("StartLimitBurst=5");
    expect(serviceSection).not.toContain("StartLimitIntervalSec=");
    expect(serviceSection).not.toContain("StartLimitBurst=");
    expect(apiUnit.split("[Service]")[0]).toContain("StartLimitIntervalSec=60s");
    expect(apiUnit.split("[Service]")[0]).toContain("StartLimitBurst=5");
    expect(collectorUnit).toContain("ProtectHome=yes");
    expect(collectorUnit).toContain("InaccessiblePaths=-@USER_HOME@/.ssh");
    expect(collectorUnit).toContain("RestrictAddressFamilies=AF_UNIX");
    expect(apiUnit).toContain("ProtectHome=yes");
    expect(apiUnit).toContain("User=@API_USER@");
    expect(apiEnv).toContain("MOTO_DEV_CENTER_HOST=127.0.0.1");
    expect(collectorEnv).toContain("MOTO_COLLECTOR_SOCKET_MODE=0660");
    expect(collectorEnv).toContain("MOTO_DOCKER_ENABLED=false");
    expect(collectorEnv).toContain("MOTO_PROJECT_ROOTS=\n");
    expect(dockerUnit).toContain("User=@DOCKER_PUBLISHER_USER@");
    expect(dockerUnit).toContain("Group=@DOCKER_BRIDGE_GROUP@");
    expect(dockerUnit).toContain("SupplementaryGroups=docker");
    expect(dockerUnit).toContain("ExecStart=@DEPLOY_ROOT@/current/bin/moto-docker-publisher");
    expect(dockerUnit).toContain("Environment=MOTO_DOCKER_REQUIRE_ISOLATION=1");
    expect(dockerUnit).toContain("ProtectHome=yes");
    expect(dockerUnit).toContain("ProtectSystem=strict");
    expect(dockerUnit).toContain("PrivateNetwork=yes");
    expect(dockerUnit).toContain("RestrictAddressFamilies=AF_UNIX");
    expect(dockerUnit).toContain("NoNewPrivileges=yes");
    expect(dockerUnit).toContain("CapabilityBoundingSet=");
    expect(dockerUnit).toContain("AmbientCapabilities=");
    expect(dockerUnit).toContain("RuntimeDirectory=moto-dev-center-docker");
    expect(dockerUnit).toContain("RuntimeDirectoryMode=0750");
    expect(dockerUnit).toContain("ReadWritePaths=/run/moto-dev-center-docker");
    expect(dockerUnit).toContain("-/run/moto-dev-center-workspace");
    expect(dockerUnit).toContain("-/run/moto-dev-center");
    expect(dockerUnit).not.toContain("/var/run/docker.sock");
    expect(dockerEnv).toContain("root-equivalent");
    expect(dockerEnv).toContain("MOTO_DOCKER_REQUIRE_ISOLATION=true");
    expect(dockerEnv).toContain("MOTO_DOCKER_PUBLISH_INTERVAL_SECS=5");
  });

  test("Tailscale policy example contains no credentials and docs forbid Funnel", () => {
    const policy = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/tailscale/acl-example.hujson"),
      "utf8"
    );
    expect(policy).toContain("tag:moto-dev-center");
    expect(policy).not.toMatch(/tskey-|authkey|secret/i);
    const doc = fs.readFileSync(
      path.join(REPO_ROOT, "docs/production-deployment.md"),
      "utf8"
    );
    expect(doc).toContain("Funnel");
    expect(doc).toContain("127.0.0.1");
    expect(doc).toContain("moto-dev-center");
  });
});

describe("manual workspace operator release packaging", () => {
  test("packages the reviewed manual CLI binary with checksum/manifest metadata and no service activation", () => {
    const root = makeTemp("operator-package");
    const env = testEnv(root);
    makeStaticDir(root);
    const result = packageRelease(root, "1.0.0", "op111");
    expect(result.code).toBe(0);
    const releaseDir = path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-op111");
    const operatorBin = path.join(releaseDir, "bin", "moto-workspace-operator");
    expect(fs.existsSync(operatorBin)).toBe(true);
    expect(fs.statSync(operatorBin).mode & 0o111).not.toBe(0);
    const manifest = JSON.parse(
      fs.readFileSync(path.join(releaseDir, "release.json"), "utf8")
    ) as Record<string, unknown>;
    expect(manifest.has_workspace_operator).toBe(true);
    expect(manifest.components).toContain("workspace_operator");
    const checksums = fs.readFileSync(path.join(releaseDir, "SHA256SUMS"), "utf8");
    expect(checksums).toContain("bin/moto-workspace-operator");
    // Operator is a release CLI binary, not an enabled systemd service.
    expect(
      fs.existsSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-workspace-operator.service"))
    ).toBe(false);
    expect(
      fs.existsSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-workspace-executor.service"))
    ).toBe(false);
    const deployScript = fs.readFileSync(
      path.join(SCRIPTS, "deploy-production.sh"),
      "utf8"
    );
    expect(deployScript).not.toContain("--enable-workspace-operations");
    expect(deployScript).not.toContain("moto-workspace-executor.service");

    const symlinkTarget = path.join(root, "external-operator");
    fs.writeFileSync(symlinkTarget, "#!/bin/sh\nexit 0\n");
    fs.chmodSync(symlinkTarget, 0o755);
    const operatorLink = path.join(root, "operator-link");
    fs.symlinkSync(symlinkTarget, operatorLink);
    const rejected = runScript("package-release.sh", [
      "--output-root",
      path.join(root, "rejected-operator"),
      "--api-bin",
      compatibleStub(),
      "--collector-bin",
      compatibleStub(),
      "--publisher-bin",
      compatibleStub(),
      "--docker-publisher-bin",
      compatibleStub(),
      "--ai-usage-publisher-bin",
      compatibleStub(),
      "--workspace-operator-bin",
      operatorLink,
      "--static-dir",
      path.join(root, "web-build"),
      "--version",
      "9.9.9",
      "--git-commit",
      "bad",
    ]);
    expect(rejected.code).not.toBe(0);
    expect(rejected.stderr).toContain("workspace operator binary must not be a symlink");
  });
});

describe("workspace metadata publisher deployment", () => {
  test("packages and verifies the workspace publisher binary and rejects unsafe publishers", () => {
    const root = makeTemp("publisher-package");
    const env = testEnv(root);
    makeStaticDir(root);
    const result = packageRelease(root, "1.0.0", "pub111");
    expect(result.code).toBe(0);
    const releaseDir = path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-pub111");
    expect(fs.existsSync(path.join(releaseDir, "bin", "moto-workspace-publisher"))).toBe(true);
    const manifest = JSON.parse(
      fs.readFileSync(path.join(releaseDir, "release.json"), "utf8")
    ) as Record<string, unknown>;
    expect(manifest.has_workspace_publisher).toBe(true);
    expect(manifest.components).toContain("workspace_publisher");
    const checksums = fs.readFileSync(path.join(releaseDir, "SHA256SUMS"), "utf8");
    expect(checksums).toContain("bin/moto-workspace-publisher");

    const outside = path.join(root, "outside-publisher");
    fs.writeFileSync(outside, "not allowed");
    const symlinkPublisher = path.join(root, "publisher-link");
    fs.symlinkSync(outside, symlinkPublisher);
    const rejected = runScript("package-release.sh", [
      "--output-root",
      path.join(root, "rejected-opt"),
      "--api-bin",
      compatibleStub(),
      "--collector-bin",
      compatibleStub(),
      "--publisher-bin",
      symlinkPublisher,
      "--docker-publisher-bin",
      compatibleStub(),
      "--ai-usage-publisher-bin",
            compatibleStub(),
      "--workspace-operator-bin",
            compatibleStub(),
      "--static-dir",
      path.join(root, "web-build"),
      "--version",
      "9.9.9",
      "--git-commit",
      "bad",
    ]);
    expect(rejected.code).not.toBe(0);
    expect(rejected.stderr).toContain("publisher binary must not be a symlink");
  });

  test("fresh install configures publisher service, restricted bridge env, and isolated collector", () => {
    const root = makeTemp("publisher-install");
    const sourceRoot = makeTemp("publisher-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    const sourceEnv = testEnv(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "pub222").code).toBe(0);
    const env = admin.env(root);
    const result = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        sourceEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-pub222",
        "--no-start",
      ],
      env
    );
    expect(result.code).toBe(0);
    const publisherEnv = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env"),
      "utf8"
    );
    const collectorEnv = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"),
      "utf8"
    );
    const publisherUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-workspace-publisher.service"),
      "utf8"
    );
    const collectorUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"),
      "utf8"
    );
    const bridgeDir = path.join(root, "moto-dev-center-workspace");
    expect(publisherEnv).toContain("MOTO_PROJECT_ROOTS=/home/");
    expect(publisherEnv).toContain(`MOTO_WORKSPACE_METADATA_DIR=${bridgeDir}`);
    expect(publisherEnv).toContain("MOTO_AGENT_STATUS_DIR=\n");
    expect(publisherEnv).toContain("MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES=262144");
    expect(publisherEnv).toContain("MOTO_WORKSPACE_REQUIRE_ISOLATION=true");
    expect(collectorEnv).toContain(`MOTO_WORKSPACE_METADATA_DIR=${bridgeDir}`);
    expect(collectorEnv).toContain("MOTO_WORKSPACE_METADATA_GROUP=moto-dev-center-workspace");
    expect(collectorEnv).toContain("MOTO_WORKSPACE_METADATA_OWNER_UID=");
    expect(collectorEnv).toContain("MOTO_PROJECT_ROOTS=\n");
    expect(collectorEnv).toContain("MOTO_AGENT_STATUS_DIR=\n");
    expect(collectorEnv).toContain("MOTO_DOCKER_ENABLED=false");
    expect(fs.existsSync(bridgeDir)).toBe(true);
    expect(publisherUnit).toContain("ProtectHome=read-only");
    expect(publisherUnit).toContain("PrivateNetwork=yes");
    expect(publisherUnit).toContain("NoNewPrivileges=yes");
    expect(publisherUnit).toContain("ReadOnlyPaths=/home/");
    expect(publisherUnit).toContain("InaccessiblePaths=-/home/");
    expect(publisherUnit).toContain(".ssh");
    expect(publisherUnit).toContain(".pi");
    expect(publisherUnit).toContain(".gnupg");
    expect(publisherUnit).toContain("-/srv/pi");
    expect(publisherUnit).toContain("Environment=MOTO_WORKSPACE_REQUIRE_ISOLATION=1");
    expect(publisherUnit).toContain("CapabilityBoundingSet=CAP_SETGID CAP_SETPCAP");
    expect(publisherUnit).toContain("AmbientCapabilities=CAP_SETGID CAP_SETPCAP");
    expect(publisherUnit).toContain("NoNewPrivileges=yes");
    expect(publisherUnit).toContain("RestrictAddressFamilies=AF_UNIX");
    expect(publisherUnit).not.toContain("SupplementaryGroups=");
    expect(publisherUnit).not.toContain("docker.sock");
    expect(publisherUnit).not.toMatch(/docker group/i);
    expect(collectorUnit).toContain("ProtectHome=yes");
    expect(collectorUnit).toContain("SupplementaryGroups=moto-dev-center-workspace");
    expect(collectorUnit).not.toContain("moto-dev-center-agent-status");
    expect(collectorUnit).not.toContain("docker.sock");
    const deploySource = fs.readFileSync(path.join(SCRIPTS, "deploy-production.sh"), "utf8");
    expect(deploySource).not.toMatch(/setfacl/);
    expect(deploySource).not.toMatch(/chmod .*\/home/);
    const log = fakeLog(root);
    expect(log).toContain("groupadd --system moto-dev-center-workspace");
    expect(log).not.toMatch(/systemctl enable --now[^\n]*moto-dev-center-workspace-publisher[^\n]*moto-dev-center-workspace-publisher/i);
    expect(log).not.toContain("systemctl ");
  });

  test("upgrade migrates bridge env keys while preserving custom keys and rejects conflicts", () => {
    const root = makeTemp("publisher-upgrade");
    const sourceRoot = makeTemp("publisher-upgrade-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    makeStaticDir(root);
    const sourceEnv = testEnv(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "up111").code).toBe(0);
    const env = admin.env(root);
    expect(
      runScript(
        "deploy-production.sh",
        [
          "install",
          "--source-root",
          sourceEnv.MOTO_DEPLOY_ROOT,
          "--release",
          "1.0.0-up111",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    expect(packageRelease(root, "2.0.0", "up222").code).toBe(0);
    const collectorEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    const legacySecureEnv = [
      "MOTO_COLLECTOR_SOCKET=" + env.MOTO_DEPLOY_RUNTIME_DIR + "/collector.sock",
      "MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector",
      "MOTO_COLLECTOR_SOCKET_MODE=0660",
      "MOTO_PROJECT_ROOTS=",
      "MOTO_GITLAB_HOSTS=",
      "MOTO_AGENT_STATUS_DIR=",
      "MOTO_AGENT_STATUS_GROUP=",
      "MOTO_SYSTEM_MOUNTS=/",
      "MOTO_DOCKER_ENABLED=false",
      "CUSTOM_OPERATOR_KEY=preserve-me",
    ].join("\n") + "\n";
    fs.writeFileSync(collectorEnvPath, legacySecureEnv);
    const publisherEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env");
    const legacyPublisherEnv = fs
      .readFileSync(publisherEnvPath, "utf8")
      .split("\n")
      .filter((line) => !line.startsWith("MOTO_WORKSPACE_REQUIRE_ISOLATION="))
      .concat("CUSTOM_PUBLISHER_KEY=keep-publisher")
      .join("\n") + "\n";
    fs.writeFileSync(publisherEnvPath, legacyPublisherEnv);

    const upgrade = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "2.0.0-up222", "--no-start"],
      env
    );
    expect(upgrade.code).toBe(0);
    const migrated = fs.readFileSync(collectorEnvPath, "utf8");
    expect(migrated).toContain("CUSTOM_OPERATOR_KEY=preserve-me");
    expect(migrated).toContain("MOTO_WORKSPACE_METADATA_DIR=");
    expect(migrated).toContain("MOTO_WORKSPACE_METADATA_GROUP=moto-dev-center-workspace");
    expect(migrated).toContain("MOTO_WORKSPACE_METADATA_OWNER_UID=");
    expect(fs.existsSync(publisherEnvPath)).toBe(true);
    const migratedPublisher = fs.readFileSync(publisherEnvPath, "utf8");
    expect(migratedPublisher).toContain("CUSTOM_PUBLISHER_KEY=keep-publisher");
    expect(migratedPublisher).toContain("MOTO_WORKSPACE_REQUIRE_ISOLATION=true");

    // A conflicting direct collector source must fail validation without switching.
    const beforeCurrent = fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"));
    const conflicting = migrated.replace("MOTO_PROJECT_ROOTS=\n", "MOTO_PROJECT_ROOTS=/home/test/projects\n");
    fs.writeFileSync(collectorEnvPath, conflicting);
    const rejected = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "2.0.0-up222", "--no-start"],
      env
    );
    expect(rejected.code).not.toBe(0);
    expect(rejected.stderr).toContain("cannot combine workspace metadata bridge");
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(beforeCurrent);
  }, 15000);

  test("rollback to a retained legacy release disables publisher and preserves isolated system monitoring", () => {
    const artifact = makeTemp("legacy-artifact");
    const artifactEnv = testEnv(artifact);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", "leg111").code).toBe(0);
    const legacyDir = path.join(artifactEnv.MOTO_DEPLOY_ROOT, "releases", "1.0.0-leg111");
    const publisherBin = path.join(legacyDir, "bin", "moto-workspace-publisher");
    fs.rmSync(publisherBin);
    const sumsPath = path.join(legacyDir, "SHA256SUMS");
    const sums = fs
      .readFileSync(sumsPath, "utf8")
      .split("\n")
      .filter((line) => !line.includes("bin/moto-workspace-publisher"))
      .join("\n");
    fs.writeFileSync(sumsPath, sums);
    expect(packageRelease(artifact, "2.0.0", "new222").code).toBe(0);

    const root = makeTemp("legacy-rollback");
    const admin = makeFakeAdmin(root);
    const env = admin.env(root);
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-new222",
        "--no-start",
      ],
      env
    );
    expect(install.code).toBe(0);
    fs.cpSync(
      legacyDir,
      path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-leg111"),
      { recursive: true }
    );
    const rollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.0.0-leg111", "--no-start"],
      env
    );
    expect(rollback.code).toBe(0);
    expect(rollback.stdout).toContain("legacy system-only release");
    expect(rollback.stdout).toContain("workspace metadata unavailable");
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(
      "releases/1.0.0-leg111"
    );
    const log = fakeLog(root);
    expect(log).not.toContain("systemctl ");
  });
});


describe("AI usage credential delivery and collector bridge verification", () => {
  function writeFileExecutable(path: string, body: string) {
    fs.writeFileSync(path, body);
    fs.chmodSync(path, 0o755);
  }

  function writeCollectorFixture(
    label: string,
    options: {
      workspace: boolean;
      docker: boolean;
      ai: boolean;
      unitGroups?: string;
      unitPaths?: string;
      envExtra?: string;
      unitExtra?: string;
      accountGroups?: string;
      runtimeGroups?: string;
      uid?: string;
      gid?: string;
      pid?: string;
      omitPid?: boolean;
      omitStatus?: boolean;
      statusRaw?: string;
    }
  ) {
    const dir = makeTemp(label);
    const envPath = path.join(dir, "collector.env");
    const unitPath = path.join(dir, "collector.service");
    const bin = path.join(dir, "bin");
    const procRoot = path.join(dir, "proc");
    const nsenterLog = path.join(dir, "nsenter.log");
    fs.mkdirSync(bin, { recursive: true });
    const pid = options.pid ?? "4242";
    const uid = options.uid ?? "967";
    const gid = options.gid ?? "967";
    const bridgeGids = [
      options.workspace ? "963" : null,
      options.docker ? "964" : null,
      options.ai ? "962" : null,
    ].filter((value): value is string => value !== null);
    const defaultRuntimeGroups = [...bridgeGids, gid].join(" ");
    const accountGroups = options.accountGroups ?? "963 964 967";
    const runtimeGroups = options.runtimeGroups ?? defaultRuntimeGroups;
    const deployRoot = "/opt/moto-dev-center";
    const wsDir = "/run/moto-dev-center-workspace";
    const dockerDir = "/run/moto-dev-center-docker";
    const aiDir = "/run/moto-dev-center-ai-usage";
    const groups = [
      options.workspace ? "moto-dev-center-workspace" : null,
      options.docker ? "moto-dev-center-docker" : null,
      options.ai ? "moto-dev-center-ai-usage" : null,
    ]
      .filter((value): value is string => value !== null)
      .join(" ");
    const paths = [
      deployRoot,
      options.workspace ? wsDir : null,
      options.docker ? dockerDir : null,
      options.ai ? aiDir : null,
    ]
      .filter((value): value is string => value !== null)
      .join(" ");
    fs.writeFileSync(
      envPath,
      [
        "MOTO_COLLECTOR_SOCKET=/run/moto-dev-center/collector.sock",
        "MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector",
        "MOTO_COLLECTOR_SOCKET_MODE=0660",
        `MOTO_WORKSPACE_METADATA_DIR=${options.workspace ? wsDir : ""}`,
        `MOTO_DOCKER_ENABLED=false`,
        `MOTO_DOCKER_METADATA_DIR=${options.docker ? dockerDir : ""}`,
        `MOTO_AI_USAGE_METADATA_DIR=${options.ai ? aiDir : ""}`,
        options.envExtra ?? "",
      ].join("\n") + "\n"
    );
    fs.writeFileSync(
      unitPath,
      `[Service]\nUser=moto-dev-center-collector\nGroup=moto-dev-center-collector\nSupplementaryGroups=${
        options.unitGroups ?? groups
      }\nReadOnlyPaths=${options.unitPaths ?? paths}\nInaccessiblePaths=-/home/moto/.ssh -/home/moto/.pi -/home/moto/.gnupg -/srv/pi\n${
        options.unitExtra ?? ""
      }\n`
    );
    const procPidDir = path.join(procRoot, pid);
    if (!options.omitStatus) {
      fs.mkdirSync(procPidDir, { recursive: true });
      const status =
        options.statusRaw ??
        [
          "Name:\tmoto-collector",
          `Uid:\t${uid}\t${uid}\t${uid}\t${uid}`,
          `Gid:\t${gid}\t${gid}\t${gid}\t${gid}`,
          `Groups:\t${runtimeGroups}`,
          "CapInh:\t0000000000000000",
          "CapPrm:\t0000000000000000",
          "CapEff:\t0000000000000000",
          "CapBnd:\t0000000000000000",
          "CapAmb:\t0000000000000000",
          "NoNewPrivs:\t1",
        ].join("\n") + "\n";
      fs.writeFileSync(path.join(procPidDir, "status"), status);
    }
    writeFileExecutable(
      path.join(bin, "getent"),
      `#!/usr/bin/env bash
if [[ "\${1:-}" == "group" ]]; then
  case "\${2:-}" in
    moto-dev-center-ai-usage) echo "moto-dev-center-ai-usage:x:962:" ;;
    moto-dev-center-workspace) echo "moto-dev-center-workspace:x:963:" ;;
    moto-dev-center-docker) echo "moto-dev-center-docker:x:964:" ;;
    moto-dev-center-collector) echo "moto-dev-center-collector:x:967:" ;;
    moto-dev-center-ai-usage-creds) echo "moto-dev-center-ai-usage-creds:x:961:" ;;
    moto-dev-center-ai-usage-local) echo "moto-dev-center-ai-usage-local:x:960:" ;;
    moto-dev-center-agent-status) echo "moto-dev-center-agent-status:x:959:" ;;
    docker) echo "docker:x:999:" ;;
    *) exit 2 ;;
  esac
  exit 0
fi
exit 2
`
    );
    writeFileExecutable(
      path.join(bin, "id"),
      `#!/usr/bin/env bash
if [[ "\${1:-}" == "-u" && "\${2:-}" == "moto-dev-center-collector" ]]; then
  echo 967
  exit 0
fi
if [[ "\${1:-}" == "-G" && "\${2:-}" == "moto-dev-center-collector" ]]; then
  echo "${accountGroups}"
  exit 0
fi
exec /usr/bin/id "$@"
`
    );
    writeFileExecutable(
      path.join(bin, "systemctl"),
      `#!/usr/bin/env bash
if [[ "$*" == *"MainPID"* ]]; then
  echo "\${FAKE_COLLECTOR_MAINPID:-4242}"
  exit 0
fi
exit 1
`
    );
    writeFileExecutable(
      path.join(bin, "nsenter"),
      `#!/usr/bin/env bash
set -euo pipefail
if [[ -n "\${FAKE_NSENTER_LOG:-}" ]]; then
  printf '%s\n' "$*" >> "\${FAKE_NSENTER_LOG}"
fi
for arg in "$@"; do
  if [[ "$arg" == "true" ]]; then
    [[ "\${FAKE_NSENTER_PREFLIGHT_FAIL:-0}" == "1" ]] && exit 1
    exit 0
  fi
done
if [[ -n "\${FAKE_NSENTER_PROBE_EXIT:-}" ]]; then
  exit "\${FAKE_NSENTER_PROBE_EXIT}"
fi
mode=""
for arg in "$@"; do
  case "$arg" in
    readable-path|denied-path) mode="$arg" ;;
  esac
done
if [[ -n "\${FAKE_PROBE_INCONCLUSIVE:-}" ]]; then
  echo "PROBE_INCONCLUSIVE \${FAKE_PROBE_INCONCLUSIVE}"
  exit 0
fi
if [[ "$mode" == "readable-path" ]]; then
  if [[ "\${FAKE_READABLE_INACCESSIBLE:-0}" == "1" ]]; then
    echo "PROBE_INACCESSIBLE"
  else
    echo "PROBE_CONFIRMED_READABLE"
  fi
  exit 0
fi
if [[ "$mode" == "denied-path" ]]; then
  if [[ "\${FAKE_DENIED_ACCESSIBLE:-0}" == "1" ]]; then
    echo "PROBE_ACCESSIBLE /etc/moto-dev-center/credentials/opencode-api-key"
  else
    echo "PROBE_CONFIRMED_DENIED"
  fi
  exit 0
fi
echo "PROBE_INCONCLUSIVE unknown_mode"
exit 0
`
    );
    return {
      dir,
      envPath,
      unitPath,
      deployRoot,
      wsDir,
      dockerDir,
      aiDir,
      bin,
      procRoot,
      nsenterLog,
      pid,
      omitPid: options.omitPid ?? false,
    };
  }

  function runCollectorVerifier(
    fixture: ReturnType<typeof writeCollectorFixture>,
    extra: string[] = [],
    env: Record<string, string> = {}
  ) {
    const args = [
      "--collector-unit",
      fixture.unitPath,
      "--collector-env",
      fixture.envPath,
      "--deploy-root",
      fixture.deployRoot,
      "--workspace-group",
      "moto-dev-center-workspace",
      "--workspace-bridge-dir",
      fixture.wsDir,
      "--docker-group",
      "moto-dev-center-docker",
      "--docker-bridge-dir",
      fixture.dockerDir,
      "--ai-usage-group",
      "moto-dev-center-ai-usage",
      "--ai-bridge-dir",
      fixture.aiDir,
      "--socket-group",
      "moto-dev-center-collector",
      "--collector-user",
      "moto-dev-center-collector",
      "--proc-root",
      fixture.procRoot,
      "--credential-group",
      "moto-dev-center-ai-usage-creds",
      "--ai-local-group",
      "moto-dev-center-ai-usage-local",
      "--agent-group",
      "moto-dev-center-agent-status",
      "--credential-source",
      "/etc/moto-dev-center/credentials/opencode-api-key",
      "--ai-state-dir",
      "/var/lib/moto-dev-center-ai-usage",
      "--ai-local-dir",
      "/home/moto/.local/state/moto-dev-center/ai-usage",
      "--human-home",
      "/home/moto",
    ];
    if (!fixture.omitPid) args.push("--collector-pid", fixture.pid);
    args.push(...extra);
    return runScript("verify-collector-isolation.sh", args, {
      PATH: `${fixture.bin}:${process.env.PATH ?? ""}`,
      FAKE_NSENTER_LOG: fixture.nsenterLog,
      ...env,
    });
  }

  test("collector bridge verifier accepts every workspace/Docker/AI enablement combination and rejects unexpected groups", () => {
    for (const workspace of [false, true]) {
      for (const docker of [false, true]) {
        for (const ai of [false, true]) {
          const fixture = writeCollectorFixture(`collector-combo-${workspace}-${docker}-${ai}`, {
            workspace,
            docker,
            ai,
          });
          const result = runCollectorVerifier(fixture);
          expect(
            result.code,
            `workspace=${workspace} docker=${docker} ai=${ai}: ${result.stderr}`
          ).toBe(0);
          expect(result.stdout).toContain("collector bridge isolation verified");
        }
      }
    }

    // Native RC3 evidence: AI group GID 962 is supplied only via systemd SupplementaryGroups at
    // runtime and is NOT present in account-level groups (963 964 967). The collector must pass.
    const runtimeOnly = writeCollectorFixture("collector-runtime-only-groups", {
      workspace: true,
      docker: true,
      ai: true,
      accountGroups: "963 964 967",
      runtimeGroups: "962 963 964 967",
    });
    const runtimeOnlyResult = runCollectorVerifier(runtimeOnly);
    expect(runtimeOnlyResult.code, runtimeOnlyResult.stderr).toBe(0);
    expect(runtimeOnlyResult.stdout).toContain("runtime_gids=[962,963,964,967]");
    expect(runtimeOnlyResult.stdout).toContain("uid=967 gid=967");
    const nsenterLog = fs.readFileSync(runtimeOnly.nsenterLog, "utf8");
    expect(nsenterLog).toContain(
      "--reuid 967 --regid 967 --groups 962,963,964,967"
    );
    expect(nsenterLog).toContain("readable-path 967 967 962,963,964,967");
    expect(nsenterLog).toContain("denied-path 967 967 962,963,964,967");

    // No systemd-only bridge group needs permanent account assignment (only primary GID 967).
    const noAccountBridgeGroups = writeCollectorFixture("collector-account-primary-only", {
      workspace: true,
      docker: true,
      ai: true,
      accountGroups: "967",
      runtimeGroups: "962 963 964 967",
    });
    expect(runCollectorVerifier(noAccountBridgeGroups).code).toBe(0);

    // Runtime Groups may omit the primary GID while still matching the exact enabled bridge set.
    const runtimeWithoutPrimary = writeCollectorFixture("collector-runtime-no-primary-listed", {
      workspace: true,
      docker: false,
      ai: true,
      accountGroups: "967",
      runtimeGroups: "962 963",
    });
    expect(runCollectorVerifier(runtimeWithoutPrimary).code).toBe(0);

    const extraRuntime = writeCollectorFixture("collector-extra-runtime-group", {
      workspace: true,
      docker: false,
      ai: true,
      runtimeGroups: "962 963 967 998",
    });
    const extraRuntimeResult = runCollectorVerifier(extraRuntime);
    expect(extraRuntimeResult.code).not.toBe(0);
    expect(extraRuntimeResult.stderr).toContain("unexpected supplementary group GID 998");

    const missingRuntime = writeCollectorFixture("collector-missing-runtime-group", {
      workspace: true,
      docker: false,
      ai: true,
      runtimeGroups: "963 967",
    });
    const missingRuntimeResult = runCollectorVerifier(missingRuntime);
    expect(missingRuntimeResult.code).not.toBe(0);
    expect(missingRuntimeResult.stderr).toContain("missing expected bridge group GID 962");

    const forbiddenRuntime = writeCollectorFixture("collector-forbidden-runtime-group", {
      workspace: true,
      docker: false,
      ai: true,
      runtimeGroups: "962 963 967 961",
    });
    const forbiddenRuntimeResult = runCollectorVerifier(forbiddenRuntime);
    expect(forbiddenRuntimeResult.code).not.toBe(0);
    expect(forbiddenRuntimeResult.stderr).toContain("forbidden credential-group GID 961");

    for (const [forbiddenGid, label] of [
      ["961", "credential-group"],
      ["960", "local-input-group"],
      ["999", "docker-group"],
    ] as const) {
      const forbiddenAccount = writeCollectorFixture(`collector-account-forbidden-${forbiddenGid}`, {
        workspace: true,
        docker: false,
        ai: true,
        accountGroups: `963 964 967 ${forbiddenGid}`,
      });
      const forbiddenAccountResult = runCollectorVerifier(forbiddenAccount);
      expect(forbiddenAccountResult.code).not.toBe(0);
      expect(forbiddenAccountResult.stderr).toContain(
        `collector account retains forbidden ${label} GID ${forbiddenGid}`
      );
    }

    const extraGroup = writeCollectorFixture("collector-rogue-group", {
      workspace: true,
      docker: false,
      ai: true,
      unitGroups: "moto-dev-center-workspace moto-dev-center-ai-usage rogue-group",
    });
    const extraResult = runCollectorVerifier(extraGroup);
    expect(extraResult.code).not.toBe(0);
    expect(extraResult.stderr).toContain("collector unit bridge group mismatch");

    const missingAi = writeCollectorFixture("collector-missing-ai-group", {
      workspace: true,
      docker: false,
      ai: true,
      unitGroups: "moto-dev-center-workspace",
      unitPaths: "/opt/moto-dev-center /run/moto-dev-center-workspace",
    });
    expect(runCollectorVerifier(missingAi).code).not.toBe(0);

    const disabledButPresent = writeCollectorFixture("collector-disabled-ai-present", {
      workspace: true,
      docker: false,
      ai: false,
      unitGroups: "moto-dev-center-workspace moto-dev-center-ai-usage",
      unitPaths:
        "/opt/moto-dev-center /run/moto-dev-center-workspace /run/moto-dev-center-ai-usage",
    });
    const disabledResult = runCollectorVerifier(disabledButPresent);
    expect(disabledResult.code).not.toBe(0);
    expect(disabledResult.stderr).toContain("collector unit bridge group mismatch");

    const credentialEnv = writeCollectorFixture("collector-credential-env", {
      workspace: true,
      docker: false,
      ai: true,
      envExtra: "MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE=/etc/moto-dev-center/credentials/opencode-api-key",
    });
    const credentialEnvResult = runCollectorVerifier(credentialEnv);
    expect(credentialEnvResult.code).not.toBe(0);
    expect(credentialEnvResult.stderr).toContain("must not expose AI credential/private state configuration");

    const credentialSourcePath = writeCollectorFixture("collector-credential-path-env", {
      workspace: true,
      docker: false,
      ai: true,
      envExtra: "CUSTOM_KEY=/etc/moto-dev-center/credentials/opencode-api-key",
    });
    const credentialSourcePathResult = runCollectorVerifier(credentialSourcePath);
    expect(credentialSourcePathResult.code).not.toBe(0);
    expect(credentialSourcePathResult.stderr).toContain("must not contain the credential source path");

    const forbiddenGroup = writeCollectorFixture("collector-forbidden-group", {
      workspace: true,
      docker: false,
      ai: true,
      unitExtra: "InaccessiblePaths=-/moto-dev-center-ai-usage-creds",
    });
    const forbiddenGroupResult = runCollectorVerifier(forbiddenGroup);
    expect(forbiddenGroupResult.code).not.toBe(0);
    expect(forbiddenGroupResult.stderr).toContain("forbidden credential/private group");

    const forbiddenPath = writeCollectorFixture("collector-forbidden-path", {
      workspace: true,
      docker: false,
      ai: true,
      unitExtra: "ReadWritePaths=/etc/moto-dev-center/credentials/opencode-api-key",
    });
    const forbiddenPathResult = runCollectorVerifier(forbiddenPath);
    expect(forbiddenPathResult.code).not.toBe(0);
    expect(forbiddenPathResult.stderr).toContain("forbidden credential/private path");
  });

  test("collector runtime procfs, PID, namespace, and structured access probes fail closed", () => {
    const valid = () =>
      writeCollectorFixture("collector-runtime-fail-closed", {
        workspace: true,
        docker: false,
        ai: true,
        runtimeGroups: "962 963 967",
      });

    // Missing MainPID resolution / missing or invalid procfs data.
    const pidResolutionFixture = writeCollectorFixture("collector-pid-resolution", {
      workspace: true,
      docker: false,
      ai: true,
      omitPid: true,
    });
    expect(runCollectorVerifier(pidResolutionFixture, [], { FAKE_COLLECTOR_MAINPID: "0" }).code).not.toBe(0);
    expect(runCollectorVerifier(pidResolutionFixture).code).toBe(0);

    const missingProc = writeCollectorFixture("collector-missing-proc", {
      workspace: true,
      docker: false,
      ai: true,
      omitStatus: true,
    });
    const missingProcResult = runCollectorVerifier(missingProc);
    expect(missingProcResult.code).not.toBe(0);
    expect(missingProcResult.stderr).toContain("process status is unavailable");

    const wrongUid = writeCollectorFixture("collector-wrong-uid", {
      workspace: true,
      docker: false,
      ai: true,
      uid: "1234",
      runtimeGroups: "962 963 1234",
    });
    expect(runCollectorVerifier(wrongUid).stderr).toContain("runtime UID mismatch");

    const wrongGid = writeCollectorFixture("collector-wrong-gid", {
      workspace: true,
      docker: false,
      ai: true,
      gid: "1234",
      runtimeGroups: "962 963 1234",
    });
    expect(runCollectorVerifier(wrongGid).stderr).toContain("runtime GID mismatch");

    const malformedStatus = writeCollectorFixture("collector-malformed-status", {
      workspace: true,
      docker: false,
      ai: true,
      statusRaw: "Name:\tmoto-collector\nUid:\t967\t967\nGid:\t967\t967\t967\t967\nGroups:\t962 963 967\n",
    });
    expect(runCollectorVerifier(malformedStatus).stderr).toContain("invalid procfs Uid fields");

    const nonNumericGroups = writeCollectorFixture("collector-nonnumeric-groups", {
      workspace: true,
      docker: false,
      ai: true,
      statusRaw:
        "Name:\tmoto-collector\nUid:\t967\t967\t967\t967\nGid:\t967\t967\t967\t967\nGroups:\t962 abc 967\n",
    });
    expect(runCollectorVerifier(nonNumericGroups).stderr).toContain("invalid procfs Groups token");

    const duplicateGroups = writeCollectorFixture("collector-duplicate-groups", {
      workspace: true,
      docker: false,
      ai: true,
      runtimeGroups: "962 962 963 967",
    });
    expect(runCollectorVerifier(duplicateGroups).stderr).toContain("duplicate group GID");

    // Namespace preflight/probe failures and unsafe access results.
    const namespaceFail = runCollectorVerifier(valid(), [], { FAKE_NSENTER_PREFLIGHT_FAIL: "1" });
    expect(namespaceFail.code).not.toBe(0);
    expect(namespaceFail.stderr).toContain("cannot enter collector mount namespace");

    const probeExecFail = runCollectorVerifier(valid(), [], { FAKE_NSENTER_PROBE_EXIT: "126" });
    expect(probeExecFail.code).not.toBe(0);
    expect(probeExecFail.stderr).toContain("probe execution failure");

    const probeInconclusive = runCollectorVerifier(valid(), [], {
      FAKE_PROBE_INCONCLUSIVE: "credential_gid_mismatch",
    });
    expect(probeInconclusive.code).not.toBe(0);
    expect(probeInconclusive.stderr).toContain("inconclusive collector");

    const readableFail = runCollectorVerifier(valid(), [], { FAKE_READABLE_INACCESSIBLE: "1" });
    expect(readableFail.code).not.toBe(0);
    expect(readableFail.stderr).toContain("cannot read required bridge path");

    const deniedAccess = runCollectorVerifier(valid(), [], { FAKE_DENIED_ACCESSIBLE: "1" });
    expect(deniedAccess.code).not.toBe(0);
    expect(deniedAccess.stderr).toContain("can access forbidden credential/private path");
  });

  test("LoadCredential production delivery, source permissions, migration, activation/deactivation, and upgrade preservation", () => {
    const root = makeTemp("credential-load-delivery");
    const artifact = makeTemp("credential-load-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    const artifactEnv = testEnv(artifact);
    expect(packageRelease(artifact, "1.0.0", "ld111").code).toBe(0);
    expect(packageRelease(artifact, "2.0.0", "ld222").code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const aiDir = path.join(root, "ai-runtime");
    const stateDir = path.join(root, "ai-state");
    const localDir = path.join(root, "ai-local");
    const credentialDir = path.join(root, "credentials");
    const credentialFile = path.join(credentialDir, "opencode-api-key");
    fs.mkdirSync(credentialDir, { recursive: true });
    fs.chmodSync(credentialDir, 0o755);
    fs.writeFileSync(credentialFile, "synthetic-credential-not-real\n");
    fs.chmodSync(credentialFile, 0o640);
    const env = admin.env(root, {
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: aiDir,
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: stateDir,
      MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: localDir,
      MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: credentialFile,
    });
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-ld111",
        "--no-start",
      ],
      env
    );
    expect(install.code, `${install.stdout}\n${install.stderr}`).toBe(0);
    const envPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "ai-usage-publisher.env");
    const aiEnv = () => fs.readFileSync(envPath, "utf8");
    const aiUnit = () =>
      fs.readFileSync(
        path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-ai-usage-publisher.service"),
        "utf8"
      );
    // Disabled default has no LoadCredential; enabling validates root/group-restricted source dir 0700.
    expect(aiUnit()).not.toContain("LoadCredential=");
    fs.writeFileSync(path.join(root, "fake-admin.log"), "");
    const insecureDir = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      env
    );
    expect(insecureDir.code).not.toBe(0);
    expect(insecureDir.stderr).toContain("source directory must have mode 0700");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(fakeLog(root)).toBe("");
    fs.chmodSync(credentialDir, 0o700);
    const sourceLinkDir = path.join(root, "credentials-link");
    fs.symlinkSync(credentialDir, sourceLinkDir);
    const symlinkSourceDir = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      { ...env, MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: path.join(sourceLinkDir, "opencode-api-key") }
    );
    expect(symlinkSourceDir.code).not.toBe(0);
    expect(symlinkSourceDir.stderr.toLowerCase()).toContain("symlink");
    fs.rmSync(sourceLinkDir);
    fs.chmodSync(credentialFile, 0o644);
    const insecureFile = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      env
    );
    expect(insecureFile.code).not.toBe(0);
    expect(insecureFile.stderr).toContain("restricted mode 0640 or 0400");
    fs.chmodSync(credentialFile, 0o640);
    const enable = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      env
    );
    expect(enable.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=opencode-api-key");
    expect(aiEnv()).toContain(`MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE=${credentialFile}`);
    expect(aiUnit()).toContain(`LoadCredential=opencode-api-key:${credentialFile}`);
    // Credential source is referenced only by the AI publisher unit; all other units/envs deny it.
    for (const name of [
      "moto-dev-center-api.service",
      "moto-dev-center-collector.service",
      "moto-dev-center-workspace-publisher.service",
      "moto-dev-center-docker-publisher.service",
    ]) {
      const content = fs.readFileSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, name), "utf8");
      expect(content, name).not.toContain("LoadCredential=");
      expect(content, name).not.toContain(credentialFile);
    }
    for (const name of ["api.env", "collector.env", "publisher.env", "docker-publisher.env"]) {
      const content = fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, name), "utf8");
      expect(content, name).not.toContain("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE");
      expect(content, name).not.toContain(credentialFile);
    }
    const deploySource = fs.readFileSync(path.join(SCRIPTS, "deploy-production.sh"), "utf8");
    expect(deploySource).toContain("OpenCode credential source directory must be owned root:root");
    expect(deploySource).toContain("unauthorized service user can access OpenCode credential source");
    expect(deploySource).toContain("verify-collector-isolation.sh");
    expect(deploySource).not.toContain("collector unit workspace/Docker bridge group mismatch");
    expect(deploySource).toContain("LoadCredential=${AI_USAGE_OPENCODE_CREDENTIAL_ID}");

    // Simulate RC2 legacy absolute credential path and upgrade: migrate to ID + source and preserve LoadCredential.
    const marker = path.join(stateDir, "usage.sqlite3");
    fs.mkdirSync(stateDir, { recursive: true });
    fs.chmodSync(stateDir, 0o700);
    fs.writeFileSync(marker, "persisted-ai-state");
    const legacyEnv = aiEnv()
      .split("\n")
      .filter((line) => !line.startsWith("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE="))
      .map((line) =>
        line.startsWith("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=")
          ? `MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=${credentialFile}`
          : line
      )
      .join("\n");
    fs.writeFileSync(envPath, legacyEnv);
    const upgrade = runScript(
      "deploy-production.sh",
      [
        "upgrade",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-ld222",
        "--no-start",
      ],
      env
    );
    expect(upgrade.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=opencode-api-key");
    expect(aiEnv()).toContain(`MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE=${credentialFile}`);
    expect(aiUnit()).toContain(`LoadCredential=opencode-api-key:${credentialFile}`);
    expect(fs.readFileSync(marker, "utf8")).toBe("persisted-ai-state");
    expect(fs.existsSync(credentialFile)).toBe(true);

    const disable = runScript(
      "deploy-production.sh",
      ["configure", "--disable-ai-usage-opencode", "--no-start"],
      env
    );
    expect(disable.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(aiUnit()).not.toContain("LoadCredential=");
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.readFileSync(marker, "utf8")).toBe("persisted-ai-state");
    const reenable = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      env
    );
    expect(reenable.code).toBe(0);
    expect(aiUnit()).toContain(`LoadCredential=opencode-api-key:${credentialFile}`);
    expect(aiEnv()).toContain(`MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE=${credentialFile}`);
  }, 30000);
});

describe("publisher least-privilege execution strategy", () => {
  test("unit uses startup capability drop and fail-closed isolation rather than SupplementaryGroups", () => {
    const publisherUnit = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/systemd/moto-dev-center-workspace-publisher.service"),
      "utf8"
    );
    const envExample = fs.readFileSync(
      path.join(REPO_ROOT, "deploy/systemd/publisher.env.example"),
      "utf8"
    );
    const deploySource = fs.readFileSync(path.join(SCRIPTS, "deploy-production.sh"), "utf8");
    const isolationSource = fs.readFileSync(
      path.join(REPO_ROOT, "crates/publisher/src/isolation.rs"),
      "utf8"
    );
    expect(publisherUnit).not.toContain("SupplementaryGroups=");
    expect(publisherUnit).toContain("User=@PUBLISHER_USER@");
    expect(publisherUnit).toContain("Group=@WORKSPACE_METADATA_GROUP@");
    expect(publisherUnit).toContain("Environment=MOTO_WORKSPACE_REQUIRE_ISOLATION=1");
    expect(publisherUnit).toContain("NoNewPrivileges=yes");
    expect(publisherUnit).toContain("CapabilityBoundingSet=CAP_SETGID CAP_SETPCAP");
    expect(publisherUnit).toContain("AmbientCapabilities=CAP_SETGID CAP_SETPCAP");
    expect(publisherUnit).toContain("PrivateNetwork=yes");
    expect(publisherUnit).toContain("PrivateTmp=yes");
    expect(publisherUnit).toContain("ProtectHome=read-only");
    expect(publisherUnit).toContain("ReadOnlyPaths=/home/@PUBLISHER_USER@/projects");
    expect(publisherUnit).toContain("InaccessiblePaths=");
    expect(publisherUnit).not.toContain("docker.sock");
    expect(envExample).toContain("MOTO_WORKSPACE_REQUIRE_ISOLATION=true");
    expect(deploySource).toContain("MOTO_WORKSPACE_REQUIRE_ISOLATION must be true in production");
    expect(deploySource).toContain("publisher unit must not rely on SupplementaryGroups=");
    expect(isolationSource).toContain("setgroups(0, ptr::null())");
    expect(isolationSource).toContain("CAP_SETGID");
    expect(isolationSource).toContain("CAP_SETPCAP");
    expect(isolationSource).toContain("PR_CAP_AMBIENT_CLEAR_ALL");
    expect(isolationSource).toContain("PR_SET_NO_NEW_PRIVS");
    expect(isolationSource).toContain("failed to clear supplementary groups");
  });

  test("native-host verification documentation covers UID, GID, groups, capabilities, and socket access", () => {
    const doc = fs.readFileSync(
      path.join(REPO_ROOT, "docs/production-deployment.md"),
      "utf8"
    );
    for (const marker of [
      "effective UID",
      "GID",
      "supplementary groups",
      "CapInh",
      "CapPrm",
      "CapEff",
      "CapBnd",
      "CapAmb",
      "NoNewPrivs",
      "/proc/<pid>/status",
      "/proc/<pid>/fd",
      "socket"
    ]) {
      expect(doc).toContain(marker);
    }
  });
});

describe("production source-root upgrade workflow", () => {
  function makeArtifactRoot(label: string, versions: [string, string][]) {
    const artifact = makeTemp(label);
    makeStaticDir(artifact);
    const first = versions[0];
    expect(packageRelease(artifact, first[0], first[1]).code).toBe(0);
    for (const [version, commit] of versions.slice(1)) {
      expect(packageRelease(artifact, version, commit).code).toBe(0);
    }
    return artifact;
  }

  test("artifact-only validation validates an unprivileged packaged root without production env files", () => {
    const artifact = makeArtifactRoot("artifact-validate", [["1.0.0", "val111"]]);
    const artifactEnv = testEnv(artifact);
    const hostRoot = makeTemp("artifact-validate-host");
    const hostEnv = testEnv(hostRoot);
    const result = runScript(
      "deploy-production.sh",
      [
        "validate",
        "--artifact-only",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-val111"
      ],
      hostEnv
    );
    expect(result.code).toBe(0);
    expect(result.stdout).toContain("artifact validation passed");
    expect(result.stdout).toContain("1.0.0-val111");
    expect(fs.existsSync(hostEnv.MOTO_DEPLOY_ETC_DIR)).toBe(false);
    expect(fs.existsSync(hostEnv.MOTO_DEPLOY_ROOT)).toBe(false);

    const noFlag = runScript(
      "deploy-production.sh",
      [
        "validate",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-val111"
      ],
      hostEnv
    );
    expect(noFlag.code).toBe(0);
    expect(noFlag.stdout).toContain("artifact validation passed");
  });

  test("upgrade --source-root stages root-owned assets, validates before activation, migrates env, and switches release", () => {
    const root = makeTemp("source-upgrade-ok");
    const artifact = makeArtifactRoot("source-upgrade-ok-artifact", [
      ["1.0.0", "old111"],
      ["2.0.0", "new222"],
    ]);
    const artifactEnv = testEnv(artifact);
    const admin = makeFakeAdmin(root);
    const env = admin.env(root);
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-old111",
        "--no-start",
      ],
      env
    );
    expect(install.code).toBe(0);
    const collectorEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    const publisherEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env");
    // Simulate a legacy environment that lacks the new managed bridge/isolation keys.
    fs.writeFileSync(
      collectorEnvPath,
      fs
        .readFileSync(collectorEnvPath, "utf8")
        .split("\n")
        .filter((line) => !line.startsWith("MOTO_WORKSPACE_METADATA_"))
        .concat("CUSTOM_COLLECTOR_KEY=keep-collector")
        .join("\n") + "\n"
    );
    fs.writeFileSync(
      publisherEnvPath,
      fs
        .readFileSync(publisherEnvPath, "utf8")
        .split("\n")
        .filter((line) => !line.startsWith("MOTO_WORKSPACE_REQUIRE_ISOLATION="))
        .concat("CUSTOM_PUBLISHER_KEY=keep-publisher")
        .join("\n") + "\n"
    );
    const upgrade = runScript(
      "deploy-production.sh",
      [
        "upgrade",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-new222",
        "--no-start",
      ],
      env
    );
    expect(upgrade.code).toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(
      "releases/2.0.0-new222"
    );
    const newReleaseDir = path.join(env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-new222");
    expect(fs.existsSync(path.join(newReleaseDir, "bin", "moto-workspace-publisher"))).toBe(true);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-old111"))).toBe(true);
    expect(fs.readFileSync(collectorEnvPath, "utf8")).toContain("CUSTOM_COLLECTOR_KEY=keep-collector");
    expect(fs.readFileSync(collectorEnvPath, "utf8")).toContain("MOTO_WORKSPACE_METADATA_DIR=");
    expect(fs.readFileSync(publisherEnvPath, "utf8")).toContain("CUSTOM_PUBLISHER_KEY=keep-publisher");
    expect(fs.readFileSync(publisherEnvPath, "utf8")).toContain(
      "MOTO_WORKSPACE_REQUIRE_ISOLATION=true"
    );
    const log = fakeLog(root);
    expect(log).toContain("chown -R 0:0");
    expect(log).toContain("systemd-analyze verify");
  });

  test("failed upgrade --source-root restores current symlink, removes staged release, and restores env files", () => {
    const root = makeTemp("source-upgrade-fail");
    const artifact = makeArtifactRoot("source-upgrade-fail-artifact", [
      ["1.0.0", "old333"],
      ["2.0.0", "bad444"],
    ]);
    const artifactEnv = testEnv(artifact);
    const admin = makeFakeAdmin(root);
    const env = admin.env(root);
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-old333",
        "--no-start",
      ],
      env
    );
    expect(install.code).toBe(0);
    const currentLink = path.join(env.MOTO_DEPLOY_ROOT, "current");
    const beforeCurrent = fs.readlinkSync(currentLink);
    const collectorEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    const publisherEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env");
    const beforeCollectorEnv = fs.readFileSync(collectorEnvPath, "utf8");
    // Simulate a legacy production install without publisher.env.
    fs.rmSync(publisherEnvPath, { force: true });
    const failEnv = admin.env(root, { FAKE_SYSTEMD_ANALYZE_FAIL: "1" });
    const upgrade = runScript(
      "deploy-production.sh",
      [
        "upgrade",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-bad444",
        "--no-start",
      ],
      failEnv
    );
    expect(upgrade.code).not.toBe(0);
    expect(`${upgrade.stdout}\n${upgrade.stderr}`).toContain("simulated unit verification error");
    expect(`${upgrade.stdout}\n${upgrade.stderr}`).toContain("rolling back");
    expect(fs.readlinkSync(currentLink)).toBe(beforeCurrent);
    expect(
      fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-bad444"))
    ).toBe(false);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-old333"))).toBe(true);
    expect(fs.readFileSync(collectorEnvPath, "utf8")).toBe(beforeCollectorEnv);
    expect(fs.existsSync(publisherEnvPath)).toBe(false);
    const log = fakeLog(root);
    expect(log).toContain("systemd-analyze verify");
  });
});

describe("bridge group name validation", () => {
  test("renamed bridge group fits portable Linux limits and overlong group names fail before mutations", () => {
    const root = makeTemp("group-name-validation");
    const admin = makeFakeAdmin(root);
    makeStaticDir(root);
    const env = testEnv(root);
    expect(packageRelease(root, "1.0.0", "grp111").code).toBe(0);
    const longGroup = "moto-dev-center-workspace-group-name-too-long";
    expect(longGroup.length).toBeGreaterThan(32);
    const result = runScript(
      "deploy-production.sh",
      ["install", "--release", "1.0.0-grp111", "--no-start"],
      admin.env(root, { MOTO_WORKSPACE_METADATA_GROUP: longGroup })
    );
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("group name must be at most 32 characters");
    expect(fakeLog(root)).toBe("");
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(
      "releases/1.0.0-grp111"
    );

    const valid = runScript(
      "deploy-production.sh",
      ["install", "--dry-run", "--release", "1.0.0-grp111"],
      env
    );
    expect(valid.code).toBe(0);
    expect(valid.stdout).toContain("moto-dev-center-workspace");
  });
});

describe("AI usage portable service account and group names", () => {
  test("audits all new identities against 32 characters and rejects invalid/overlong names before mutations", () => {
    const defaultIdentities = [
      "moto-dev-center-ai-usage",
      "moto-dev-center-ai-usage-local",
      "moto-dev-center-ai-usage-creds",
      "moto-dev-center-docker-publisher",
      "moto-dev-center-api",
      "moto-dev-center-collector",
      "moto-dev-center-agent-status",
      "moto-dev-center-workspace",
      "moto-dev-center-docker",
    ];
    for (const identity of defaultIdentities) {
      expect(identity.length, identity).toBeLessThanOrEqual(32);
    }
    const root = makeTemp("ai-identity-validation");
    const artifact = makeTemp("ai-identity-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    const artifactEnv = testEnv(artifact);
    expect(packageRelease(artifact, "1.0.0", "nam111").code).toBe(0);
    const env = admin.env(root);
    const invalidCases: Array<[Record<string, string>, string]> = [
      [
        { MOTO_AI_USAGE_CREDENTIAL_GROUP: ["moto-dev-center-ai-usage", "credentials"].join("-") },
        "group name must be at most 32 characters",
      ],
      [
        { MOTO_AI_USAGE_GROUP: "moto-dev-center-ai-usage-primary-group-overlong" },
        "group name must be at most 32 characters",
      ],
      [
        { MOTO_AI_USAGE_LOCAL_GROUP: "moto-dev-center-ai-usage-local-group-overlong" },
        "group name must be at most 32 characters",
      ],
      [
        { MOTO_AI_USAGE_CREDENTIAL_GROUP: "Bad Group!" },
        "invalid group name",
      ],
      [
        { MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: "moto-dev-center-ai-usage-publisher-account" },
        "service user name must be at most 32 characters",
      ],
      [
        { MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: "Bad User" },
        "invalid service user name",
      ],
      [
        { MOTO_SERVICE_USER_DOCKER_PUBLISHER: "moto-dev-center-docker-publisher-account" },
        "service user name must be at most 32 characters",
      ],
    ];
    const args = [
      "install",
      "--source-root",
      artifactEnv.MOTO_DEPLOY_ROOT,
      "--release",
      "1.0.0-nam111",
      "--no-start",
    ];
    for (const [extra, expectedError] of invalidCases) {
      const result = runScript("deploy-production.sh", args, { ...env, ...extra });
      expect(result.code, JSON.stringify(extra)).not.toBe(0);
      expect(result.stderr, JSON.stringify(extra)).toContain(expectedError);
      expect(fakeLog(root), JSON.stringify(extra)).toBe("");
      expect(fs.existsSync(env.MOTO_DEPLOY_ROOT), JSON.stringify(extra)).toBe(false);
      expect(fs.existsSync(env.MOTO_DEPLOY_ETC_DIR), JSON.stringify(extra)).toBe(false);
      expect(fs.existsSync(env.MOTO_DEPLOY_SYSTEMD_DIR), JSON.stringify(extra)).toBe(false);
    }
    // Valid default names pass validation, render the renamed credential group, and register it with groupadd.
    const validDryRun = runScript("deploy-production.sh", [...args, "--dry-run"], env);
    expect(validDryRun.code).toBe(0);
    expect(fakeLog(root)).not.toMatch(/groupadd|useradd|groupdel|userdel|usermod|systemctl/);
    const validInstall = runScript("deploy-production.sh", args, env);
    expect(validInstall.code).toBe(0);
    const aiUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-ai-usage-publisher.service"),
      "utf8"
    );
    expect(aiUnit).toContain(
      "SupplementaryGroups=moto-dev-center-ai-usage-local moto-dev-center-workspace moto-dev-center-ai-usage-creds"
    );
    expect(aiUnit).not.toContain(["moto-dev-center-ai-usage", "credentials"].join("-"));
    const log = fakeLog(root);
    expect(log).toContain("groupadd --system moto-dev-center-ai-usage-creds");
    expect(log).toContain("useradd --system --no-create-home --home-dir /nonexistent");
    expect(log).toContain("moto-dev-center-ai-usage");
  });

  test("failed-install rollback removes only newly created accounts/groups and preserves pre-existing identities", () => {
    const root = makeTemp("rollback-existing-identities");
    const artifact = makeTemp("rollback-existing-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    const artifactEnv = testEnv(artifact);
    expect(packageRelease(artifact, "1.0.0", "rol111").code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const env = admin.env(root, {
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      FAKE_SYSTEMD_ANALYZE_FAIL: "1",
    });
    const result = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-rol111",
        "--no-start",
      ],
      env
    );
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("rolling back");
    const log = fakeLog(root);
    // Newly created deployment accounts/groups are cleaned up.
    expect(log).toContain("groupdel moto-dev-center-ai-usage");
    expect(log).toContain("groupdel moto-dev-center-api");
    expect(log).toContain("userdel moto-dev-center-api");
    // Pre-existing group/human identity passed via configuration are never deleted or re-created.
    expect(log).not.toContain(`groupdel ${primaryGroup}`);
    expect(log).not.toContain(`userdel ${humanUser}`);
    expect(log).not.toContain(`groupadd --system ${primaryGroup}`);
    expect(log).not.toContain(`--gid ${primaryGroup} ${humanUser}`);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "ai-usage-publisher.env"))).toBe(false);
    expect(fs.existsSync(path.join(root, "moto-dev-center-ai-usage"))).toBe(false);
  });
});


describe("publisher boot persistence and service enablement", () => {
  function stateDir(root: string): string {
    return path.join(root, "systemctl-state");
  }

  function seedUnit(root: string, unit: string, enabled: boolean, active: boolean) {
    const dir = stateDir(root);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(path.join(dir, `${unit}.enabled`), `${enabled ? "enabled" : "disabled"}\n`);
    fs.writeFileSync(path.join(dir, `${unit}.active`), `${active ? "active" : "inactive"}\n`);
  }

  function unitState(root: string, unit: string, kind: "enabled" | "active"): string {
    const file = path.join(stateDir(root), `${unit}.${kind}`);
    return fs.existsSync(file) ? fs.readFileSync(file, "utf8").trim() : kind === "enabled" ? "disabled" : "inactive";
  }

  function artifactWithTwoReleases(label: string, firstCommit: string, secondCommit: string): string {
    const artifact = makeTemp(label);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", firstCommit).code).toBe(0);
    expect(packageRelease(artifact, "2.0.0", secondCommit).code).toBe(0);
    return artifact;
  }

  const API = "moto-dev-center-api.service";
  const COLLECTOR = "moto-dev-center-collector.service";
  const PUBLISHER = "moto-dev-center-workspace-publisher.service";

  test("upgrade enables publisher when migrating an enabled production stack", () => {
    const root = makeTemp("enable-publisher-upgrade");
    const artifact = artifactWithTwoReleases("enable-publisher-artifact", "en111", "en222");
    const artifactEnv = testEnv(artifact);
    const admin = makeFakeAdmin(root);
    const env = admin.env(root);
    expect(
      runScript(
        "deploy-production.sh",
        [
          "install",
          "--source-root",
          artifactEnv.MOTO_DEPLOY_ROOT,
          "--release",
          "1.0.0-en111",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    seedUnit(root, API, true, true);
    seedUnit(root, COLLECTOR, true, true);
    seedUnit(root, PUBLISHER, false, false);
    fs.writeFileSync(path.join(root, "fake-admin.log"), "");
    const upgrade = runScript(
      "deploy-production.sh",
      [
        "upgrade",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-en222",
      ],
      env
    );
    expect(upgrade.code).toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe("releases/2.0.0-en222");
    expect(unitState(root, API, "enabled")).toBe("enabled");
    expect(unitState(root, COLLECTOR, "enabled")).toBe("enabled");
    expect(unitState(root, PUBLISHER, "enabled")).toBe("enabled");
    expect(unitState(root, PUBLISHER, "active")).toBe("active");
    const log = fakeLog(root);
    expect(log).toContain("systemctl enable moto-dev-center-workspace-publisher.service");
    expect(log).toContain(
      "systemctl restart moto-dev-center-collector.service moto-dev-center-api.service moto-dev-center-workspace-publisher.service"
    );
  }, 15000);

  test("--no-start upgrade preserves previous publisher disabled state and skips systemctl changes", () => {
    const root = makeTemp("no-start-upgrade-enable");
    const artifact = artifactWithTwoReleases("no-start-upgrade-artifact", "ns111", "ns222");
    const artifactEnv = testEnv(artifact);
    const admin = makeFakeAdmin(root);
    const env = admin.env(root);
    expect(
      runScript(
        "deploy-production.sh",
        [
          "install",
          "--source-root",
          artifactEnv.MOTO_DEPLOY_ROOT,
          "--release",
          "1.0.0-ns111",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    seedUnit(root, API, true, true);
    seedUnit(root, COLLECTOR, true, true);
    seedUnit(root, PUBLISHER, false, false);
    fs.writeFileSync(path.join(root, "fake-admin.log"), "");
    const upgrade = runScript(
      "deploy-production.sh",
      [
        "upgrade",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-ns222",
        "--no-start",
      ],
      env
    );
    expect(upgrade.code).toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe("releases/2.0.0-ns222");
    expect(unitState(root, PUBLISHER, "enabled")).toBe("disabled");
    expect(unitState(root, PUBLISHER, "active")).toBe("inactive");
    expect(unitState(root, API, "enabled")).toBe("enabled");
    expect(unitState(root, COLLECTOR, "enabled")).toBe("enabled");
    expect(fakeLog(root)).not.toContain("systemctl ");
  }, 15000);

  test("failed upgrade restores previous enablement and active state instead of leaving publisher enabled", () => {
    const root = makeTemp("failed-upgrade-enablement");
    const artifact = artifactWithTwoReleases("failed-upgrade-enablement-artifact", "fe111", "fe222");
    const artifactEnv = testEnv(artifact);
    const admin = makeFakeAdmin(root);
    const env = admin.env(root);
    expect(
      runScript(
        "deploy-production.sh",
        [
          "install",
          "--source-root",
          artifactEnv.MOTO_DEPLOY_ROOT,
          "--release",
          "1.0.0-fe111",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    seedUnit(root, API, true, true);
    seedUnit(root, COLLECTOR, true, true);
    seedUnit(root, PUBLISHER, false, false);
    fs.writeFileSync(path.join(root, "fake-admin.log"), "");
    const upgrade = runScript(
      "deploy-production.sh",
      [
        "upgrade",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-fe222",
      ],
      admin.env(root, { FAKE_SYSTEMCTL_RESTART_FAIL: "1" })
    );
    expect(upgrade.code).not.toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe("releases/1.0.0-fe111");
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-fe222"))).toBe(false);
    expect(unitState(root, API, "enabled")).toBe("enabled");
    expect(unitState(root, COLLECTOR, "enabled")).toBe("enabled");
    expect(unitState(root, PUBLISHER, "enabled")).toBe("disabled");
    expect(unitState(root, PUBLISHER, "active")).toBe("inactive");
    const log = fakeLog(root);
    expect(log).toContain("systemctl enable moto-dev-center-workspace-publisher.service");
    expect(log).toContain("systemctl disable moto-dev-center-workspace-publisher.service");
    expect(`${upgrade.stdout}\n${upgrade.stderr}`).toContain("rolling back");
  }, 15000);

  test("legacy rollback preserves collector/API enablement and --no-start skips publisher disable", () => {
    const artifact = makeTemp("legacy-enable-artifact");
    makeStaticDir(artifact);
    const artifactEnv = testEnv(artifact);
    expect(packageRelease(artifact, "1.0.0", "le111").code).toBe(0);
    const legacyDir = path.join(artifactEnv.MOTO_DEPLOY_ROOT, "releases", "1.0.0-le111");
    fs.rmSync(path.join(legacyDir, "bin", "moto-workspace-publisher"));
    const sumsPath = path.join(legacyDir, "SHA256SUMS");
    fs.writeFileSync(
      sumsPath,
      fs.readFileSync(sumsPath, "utf8").split("\n").filter((line) => !line.includes("bin/moto-workspace-publisher")).join("\n")
    );
    expect(packageRelease(artifact, "2.0.0", "ne222").code).toBe(0);

    const mkRoot = (label: string) => {
      const root = makeTemp(label);
      const admin = makeFakeAdmin(root);
      const env = admin.env(root);
      expect(
        runScript(
          "deploy-production.sh",
          [
            "install",
            "--source-root",
            artifactEnv.MOTO_DEPLOY_ROOT,
            "--release",
            "2.0.0-ne222",
            "--no-start",
          ],
          env
        ).code
      ).toBe(0);
      fs.cpSync(legacyDir, path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-le111"), { recursive: true });
      seedUnit(root, API, true, true);
      seedUnit(root, COLLECTOR, true, true);
      seedUnit(root, PUBLISHER, true, true);
      return { root, env };
    };

    const noStart = mkRoot("legacy-rollback-no-start");
    fs.writeFileSync(path.join(noStart.root, "fake-admin.log"), "");
    const skip = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.0.0-le111", "--no-start"],
      noStart.env
    );
    expect(skip.code).toBe(0);
    expect(fakeLog(noStart.root)).not.toContain("systemctl ");
    expect(unitState(noStart.root, PUBLISHER, "enabled")).toBe("enabled");

    const normal = mkRoot("legacy-rollback-enablement");
    fs.writeFileSync(path.join(normal.root, "fake-admin.log"), "");
    const rollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.0.0-le111"],
      normal.env
    );
    expect(rollback.code).toBe(0);
    expect(fs.readlinkSync(path.join(normal.env.MOTO_DEPLOY_ROOT, "current"))).toBe("releases/1.0.0-le111");
    expect(unitState(normal.root, API, "enabled")).toBe("enabled");
    expect(unitState(normal.root, COLLECTOR, "enabled")).toBe("enabled");
    expect(unitState(normal.root, PUBLISHER, "enabled")).toBe("disabled");
    const log = fakeLog(normal.root);
    expect(log).toContain("systemctl disable --now moto-dev-center-workspace-publisher.service");
    expect(log).not.toContain("systemctl enable moto-dev-center-api.service");
    expect(log).not.toContain("systemctl enable moto-dev-center-collector.service");
  }, 15000);
});

describe("publisher runtime isolation verifier", () => {
  function makeFakeIsolationCommands(root: string) {
    const bin = path.join(root, "verify-bin");
    fs.mkdirSync(bin, { recursive: true });
    const write = (name: string, body: string) => {
      const file = path.join(bin, name);
      fs.writeFileSync(file, body);
      fs.chmodSync(file, 0o755);
    };
    write("setpriv", "#!/usr/bin/env bash\nexit 0\n");
    write("curl", "#!/usr/bin/env bash\nexit 0\n");
    write(
      "nsenter",
      `#!/usr/bin/env bash
set -euo pipefail
for arg in "$@"; do
  if [[ "$arg" == "true" ]]; then
    [[ "\${FAKE_NSENTER_PREFLIGHT_FAIL:-0}" == "1" ]] && exit 1
    exit 0
  fi
done
if [[ "\${FAKE_NSENTER_PROBE_EXIT:-}" =~ ^[0-9]+$ ]]; then
  exit "$FAKE_NSENTER_PROBE_EXIT"
fi
if [[ -n "\${FAKE_NSENTER_INCONCLUSIVE:-}" ]]; then
  echo "PROBE_INCONCLUSIVE \${FAKE_NSENTER_INCONCLUSIVE}"
  exit 0
fi
rc="\${FAKE_NSENTER_PROBE_RC:-7}"
if [[ "$rc" == "0" ]]; then
  echo "PROBE_ACCESSIBLE /var/run/docker.sock"
  exit 0
fi
if [[ "$rc" == "126" || "$rc" == "127" ]]; then
  exit "$rc"
fi
echo "PROBE_CONFIRMED_DENIED"
exit 0
`
    );
    return bin;
  }

  function statusText(uid: string, gid: string, overrides: Record<string, string> = {}) {
    const fields: Record<string, string> = {
      Name: "moto-workspace-publisher",
      Uid: `${uid}\t${uid}\t${uid}\t${uid}`,
      Gid: `${gid}\t${gid}\t${gid}\t${gid}`,
      Groups: "",
      CapInh: "0000000000000000",
      CapPrm: "0000000000000000",
      CapEff: "0000000000000000",
      CapBnd: "0000000000000000",
      CapAmb: "0000000000000000",
      NoNewPrivs: "1",
      ...overrides
    };
    return Object.entries(fields)
      .map(([key, value]) => `${key}:\t${value}`)
      .join("\n") + "\n";
  }

  function runVerifier(overrides: Record<string, string> = {}, statusOverrides: Record<string, string> = {}) {
    const root = makeTemp("publisher-isolation-verify");
    const procRoot = path.join(root, "proc");
    const pidDir = path.join(procRoot, "4242");
    fs.mkdirSync(pidDir, { recursive: true });
    const user = run("id", ["-un"]).stdout.trim();
    const group = run("id", ["-gn"]).stdout.trim();
    const uid = run("id", ["-u"]).stdout.trim();
    const gid = run("id", ["-g"]).stdout.trim();
    fs.writeFileSync(path.join(pidDir, "status"), statusText(uid, gid, statusOverrides));
    const bin = makeFakeIsolationCommands(root);
    return runScript(
      "verify-publisher-isolation.sh",
      [
        "--pid",
        "4242",
        "--proc-root",
        procRoot,
        "--publisher-user",
        user,
        "--bridge-group",
        group
      ],
      { PATH: `${bin}:${process.env.PATH ?? ""}`, ...overrides }
    );
  }

  test("accepts verified publisher runtime isolation and denies Docker socket access", () => {
    const result = runVerifier();
    expect(result.code).toBe(0);
    expect(result.stdout).toContain("publisher isolation verification passed");
    expect(result.stdout).toContain("groups=empty");
    expect(result.stdout).toContain("caps=zero");
    expect(result.stdout).toContain("no_new_privs=1");
    expect(result.stdout).toContain("docker_socket=denied");
  });

  test("rejects accessible Docker socket under publisher credentials and mount namespace", () => {
    const accessible = runVerifier({ FAKE_NSENTER_PROBE_RC: "0" });
    expect(accessible.code).not.toBe(0);
    expect(accessible.stderr).toContain("publisher can access Docker socket");
    const probeFailure = runVerifier({ FAKE_NSENTER_PROBE_RC: "126" });
    expect(probeFailure.code).not.toBe(0);
    expect(probeFailure.stderr).toContain("probe execution failure");
    const inconclusive = runVerifier({ FAKE_NSENTER_INCONCLUSIVE: "credential_gid_mismatch" });
    expect(inconclusive.code).not.toBe(0);
    expect(inconclusive.stderr).toContain("inconclusive publisher Docker socket probe result");
    const namespaceFailure = runVerifier({ FAKE_NSENTER_PREFLIGHT_FAIL: "1" });
    expect(namespaceFailure.code).not.toBe(0);
    expect(namespaceFailure.stderr).toContain("cannot enter publisher mount namespace");
  });

  test("fails closed on supplementary groups, capabilities, NoNewPrivs, or wrong identity", () => {
    const cases: [Record<string, string>, string][] = [
      [{ Groups: "999" }, "supplementary groups"],
      [{ CapEff: "0000000000000001" }, "CapEff"],
      [{ CapAmb: "0000000000000001" }, "CapAmb"],
      [{ NoNewPrivs: "0" }, "NoNewPrivs"],
      [{ Gid: "0\t0\t0\t0" }, "Gid"]
    ];
    for (const [overrides, expected] of cases) {
      const result = runVerifier({}, overrides);
      expect(result.code).not.toBe(0);
      expect(result.stderr).toContain(expected);
    }
  });

  test("production verifier rejects Docker group only for API/collector and checks publisher runtime isolation", () => {
    const deploySource = fs.readFileSync(path.join(SCRIPTS, "deploy-production.sh"), "utf8");
    expect(deploySource).toContain('for user in "$API_USER" "$COLLECTOR_USER"; do');
    expect(deploySource).not.toContain('for user in "$API_USER" "$COLLECTOR_USER" "$PUBLISHER_USER"; do');
    expect(deploySource).toContain("service user has forbidden docker group membership");
    expect(deploySource).toContain('bash "$SCRIPT_DIR/verify-publisher-isolation.sh"');
    expect(deploySource).toContain('--publisher-user "$PUBLISHER_USER"');
    expect(deploySource).toContain('--bridge-group "$WORKSPACE_METADATA_GROUP"');
  });
});

describe("publisher Pi agent opt-in validation", () => {
  test("accepts existing owner-only agent status directory with blank group and rejects group mode mismatch", () => {
    const root = makeTemp("publisher-pi-optin");
    const env = testEnv(root);
    makeStaticDir(root);
    expect(packageRelease(root, "1.0.0", "pi111").code).toBe(0);
    const user = run("id", ["-un"]).stdout.trim();
    const uid = run("id", ["-u"]).stdout.trim();
    const userHome = run("getent", ["passwd", user]).stdout.trim().split(":")[5];
    const statusDir = path.join(root, "agent-status");
    const bridgeDir = path.join(root, "moto-dev-center-workspace");
    fs.mkdirSync(statusDir, { recursive: true });
    fs.chmodSync(statusDir, 0o700);
    fs.mkdirSync(bridgeDir, { recursive: true });
    fs.chmodSync(bridgeDir, 0o750);
    fs.mkdirSync(env.MOTO_DEPLOY_ETC_DIR, { recursive: true });
    const socket = path.join(env.MOTO_DEPLOY_RUNTIME_DIR, "collector.sock");
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"),
      [
        "MOTO_DEV_CENTER_HOST=127.0.0.1",
        "MOTO_DEV_CENTER_PORT=3000",
        "MOTO_DEV_CENTER_REQUIRE_LOOPBACK=true",
        `MOTO_DEV_CENTER_STATIC_DIR=${env.MOTO_DEPLOY_ROOT}/current/share/web`,
        `MOTO_COLLECTOR_SOCKET=${socket}`,
      ].join("\n") + "\n"
    );
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"),
      [
        `MOTO_COLLECTOR_SOCKET=${socket}`,
        "MOTO_COLLECTOR_SOCKET_GROUP=moto-dev-center-collector",
        "MOTO_COLLECTOR_SOCKET_MODE=0660",
        "MOTO_PROJECT_ROOTS=",
        "MOTO_GITLAB_HOSTS=",
        "MOTO_AGENT_STATUS_DIR=",
        "MOTO_AGENT_STATUS_GROUP=",
        `MOTO_WORKSPACE_METADATA_DIR=${bridgeDir}`,
        "MOTO_WORKSPACE_METADATA_GROUP=moto-dev-center-workspace",
        `MOTO_WORKSPACE_METADATA_OWNER_UID=${uid}`,
        "MOTO_SYSTEM_MOUNTS=/",
        "MOTO_DOCKER_ENABLED=false",
      ].join("\n") + "\n"
    );
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env"),
      [
        `MOTO_PROJECT_ROOTS=${userHome}/projects`,
        "MOTO_GITLAB_HOSTS=",
        `MOTO_WORKSPACE_METADATA_DIR=${bridgeDir}`,
        "MOTO_WORKSPACE_METADATA_GROUP=moto-dev-center-workspace",
        "MOTO_WORKSPACE_REQUIRE_ISOLATION=true",
        "MOTO_WORKSPACE_PUBLISH_INTERVAL_SECS=5",
        "MOTO_WORKSPACE_METADATA_MAX_FILE_BYTES=262144",
        `MOTO_AGENT_STATUS_DIR=${statusDir}`,
        "MOTO_AGENT_STATUS_GROUP=",
      ].join("\n") + "\n"
    );
    const accepted = runScript("deploy-production.sh", ["validate"], env);
    expect(accepted.code).toBe(0);
    expect(accepted.stdout).toContain("configuration validation passed");

    const groupPublisher = fs
      .readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env"), "utf8")
      .replace("MOTO_AGENT_STATUS_GROUP=", "MOTO_AGENT_STATUS_GROUP=1234");
    fs.writeFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env"), groupPublisher);
    const malformed = runScript("deploy-production.sh", ["validate"], env);
    expect(malformed.code).not.toBe(0);
    expect(malformed.stderr).toContain("publisher group-mode MOTO_AGENT_STATUS_DIR must have mode 0750");
  });
});

describe("secure Docker metadata publisher deployment and rollback", () => {
  function installWithAdmin(label: string, version = "1.0.0", commit = "dok111") {
    const root = makeTemp(label);
    const sourceRoot = makeTemp(`${label}-source`);
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    expect(packageRelease(sourceRoot, version, commit).code).toBe(0);
    const env = admin.env(root);
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        path.join(root, "unused"),
        "--release",
        version + "-" + commit,
        "--no-start",
      ],
      env
    );
    return { root, admin, env, sourceRoot, install };
  }

  test("default install leaves Docker monitoring disabled and installs isolated unit", () => {
    const root = makeTemp("docker-default-install");
    const sourceRoot = makeTemp("docker-default-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "def111").code).toBe(0);
    const env = admin.env(root);
    const result = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        path.join(sourceRoot, "opt"),
        "--release",
        "1.0.0-def111",
        "--no-start",
      ],
      env
    );
    expect(result.code).toBe(0);
    const collectorEnv = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"),
      "utf8"
    );
    expect(collectorEnv).toContain("MOTO_DOCKER_ENABLED=false");
    expect(collectorEnv).toMatch(/MOTO_DOCKER_METADATA_DIR=\n/);
    const dockerEnv = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_ETC_DIR, "docker-publisher.env"),
      "utf8"
    );
    expect(dockerEnv).toContain("MOTO_DOCKER_REQUIRE_ISOLATION=true");
    const dockerUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-docker-publisher.service"),
      "utf8"
    );
    expect(dockerUnit).toContain("SupplementaryGroups=docker");
    const collectorUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"),
      "utf8"
    );
    expect(collectorUnit).toContain("SupplementaryGroups=moto-dev-center-workspace\n");
    expect(collectorUnit).not.toContain("moto-dev-center-docker");
    const log = fakeLog(root);
    expect(log).not.toMatch(/systemctl enable[^\n]*moto-dev-center-docker-publisher/);
    expect(log).toContain("groupadd --system moto-dev-center-docker");
    expect(log).toContain("useradd --system --no-create-home --home-dir /nonexistent");
  }, 15000);

  test("explicit activation requires risk acceptance, applies bridge, and disablement removes it", () => {
    const root = makeTemp("docker-activation");
    const sourceRoot = makeTemp("docker-activation-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "act111").code).toBe(0);
    const env = admin.env(root);
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        path.join(sourceRoot, "opt"),
        "--release",
        "1.0.0-act111",
        "--no-start",
      ],
      env
    );
    expect(install.code).toBe(0);

    const missingRisk = runScript(
      "deploy-production.sh",
      ["configure", "--enable-docker-monitoring", "--no-start"],
      env
    );
    expect(missingRisk.code).not.toBe(0);
    expect(missingRisk.stderr).toContain("--accept-docker-socket-risk");
    const missingEnable = runScript(
      "deploy-production.sh",
      ["configure", "--accept-docker-socket-risk", "--no-start"],
      env
    );
    expect(missingEnable.code).not.toBe(0);
    expect(missingEnable.stderr).toContain("--enable-docker-monitoring");
    const legacyFlag = runScript(
      "deploy-production.sh",
      ["configure", "--enable-docker", "--no-start"],
      env
    );
    expect(legacyFlag.code).not.toBe(0);
    expect(legacyFlag.stderr).toContain("Docker opt-in is not supported");

    const activate = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--enable-docker-monitoring",
        "--accept-docker-socket-risk",
        "--no-start",
      ],
      env
    );
    expect(activate.code).toBe(0);
    expect(activate.stdout).toContain("root-equivalent");
    const collectorEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    const activatedEnv = fs.readFileSync(collectorEnvPath, "utf8");
    expect(activatedEnv).toContain("MOTO_DOCKER_METADATA_DIR=" + path.join(root, "moto-dev-center-docker"));
    expect(activatedEnv).toContain("MOTO_DOCKER_METADATA_GROUP=moto-dev-center-docker");
    expect(activatedEnv).toContain("MOTO_DOCKER_METADATA_OWNER_UID=");
    expect(activatedEnv).toContain("MOTO_DOCKER_ENABLED=false");
    const collectorUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"),
      "utf8"
    );
    expect(collectorUnit).toContain(
      "SupplementaryGroups=moto-dev-center-workspace moto-dev-center-docker"
    );
    expect(collectorUnit).toContain(
      "ReadOnlyPaths=" + path.join(root, "opt") + " /run/moto-dev-center-workspace " + path.join(root, "moto-dev-center-docker")
    );
    const log = fakeLog(root);
    expect(log).toContain("usermod -aG moto-dev-center-docker moto-dev-center-collector");
    expect(log).not.toMatch(/usermod[^\n]*\sdocker(\s|$)/);

    const disable = runScript(
      "deploy-production.sh",
      ["configure", "--disable-docker-monitoring", "--no-start"],
      env
    );
    expect(disable.code).toBe(0);
    const disabledEnv = fs.readFileSync(collectorEnvPath, "utf8");
    expect(disabledEnv).toMatch(/MOTO_DOCKER_METADATA_DIR=\n/);
    expect(disabledEnv).toContain("MOTO_DOCKER_ENABLED=false");
    const disabledUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"),
      "utf8"
    );
    expect(disabledUnit).not.toContain("moto-dev-center-docker");
  }, 15000);

  test("upgrade preserves explicitly activated Docker configuration but never enables it automatically", () => {
    const root = makeTemp("docker-upgrade");
    const sourceRoot = makeTemp("docker-upgrade-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    makeStaticDir(root);
    expect(packageRelease(sourceRoot, "1.0.0", "upg111").code).toBe(0);
    const env = admin.env(root);
    expect(
      runScript(
        "deploy-production.sh",
        [
          "install",
          "--source-root",
          path.join(sourceRoot, "opt"),
          "--release",
          "1.0.0-upg111",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    expect(
      runScript(
        "deploy-production.sh",
        ["configure", "--enable-docker-monitoring", "--accept-docker-socket-risk", "--no-start"],
        env
      ).code
    ).toBe(0);
    expect(packageRelease(root, "2.0.0", "upg222").code).toBe(0);
    const upgrade = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "2.0.0-upg222", "--no-start"],
      env
    );
    expect(upgrade.code).toBe(0);
    const envAfter = fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"), "utf8");
    expect(envAfter).toContain("MOTO_DOCKER_METADATA_DIR=" + path.join(root, "moto-dev-center-docker"));
    expect(fs.readFileSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"), "utf8")).toContain(
      "SupplementaryGroups=moto-dev-center-workspace moto-dev-center-docker"
    );
  }, 15000);

  test("rollback to retained release without Docker publisher disables Docker bridge safely", () => {
    const artifact = makeTemp("docker-legacy-artifact");
    const artifactEnv = testEnv(artifact);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", "dleg11").code).toBe(0);
    const legacyDir = path.join(artifactEnv.MOTO_DEPLOY_ROOT, "releases", "1.0.0-dleg11");
    fs.rmSync(path.join(legacyDir, "bin", "moto-docker-publisher"));
    const sumsPath = path.join(legacyDir, "SHA256SUMS");
    fs.writeFileSync(
      sumsPath,
      fs.readFileSync(sumsPath, "utf8").split("\n").filter((line) => !line.includes("bin/moto-docker-publisher")).join("\n")
    );
    expect(packageRelease(artifact, "2.0.0", "dnew22").code).toBe(0);
    const root = makeTemp("docker-legacy-rollback");
    const admin = makeFakeAdmin(root);
    const env = admin.env(root);
    expect(
      runScript(
        "deploy-production.sh",
        [
          "install",
          "--source-root",
          path.join(artifact, "opt"),
          "--release",
          "2.0.0-dnew22",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    expect(
      runScript(
        "deploy-production.sh",
        ["configure", "--enable-docker-monitoring", "--accept-docker-socket-risk", "--no-start"],
        env
      ).code
    ).toBe(0);
    fs.cpSync(legacyDir, path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-dleg11"), { recursive: true });
    const rollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.0.0-dleg11", "--no-start"],
      env
    );
    expect(rollback.code).toBe(0);
    expect(rollback.stdout).toContain("Docker publisher disabled");
    const envAfter = fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"), "utf8");
    expect(envAfter).toMatch(/MOTO_DOCKER_METADATA_DIR=\n/);
    const unitAfter = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"),
      "utf8"
    );
    expect(unitAfter).not.toContain("moto-dev-center-docker");
  }, 15000);
});

describe("access probe permission semantics", () => {
  const probeScript = path.join(SCRIPTS, "access-probe.sh");

  function currentIdentity() {
    const status = fs.readFileSync("/proc/self/status", "utf8");
    const value = (key: string) =>
      status
        .split("\n")
        .find((line) => line.startsWith(`${key}:`))
        ?.slice(key.length + 1)
        .trim() ?? "";
    return {
      uid: value("Uid").split(/\s+/)[1] ?? "",
      gid: value("Gid").split(/\s+/)[1] ?? "",
      groups: value("Groups").split(/\s+/).filter(Boolean).join(","),
    };
  }

  function runProbe(
    mode: "denied-path" | "socket-denied" | "readable-path",
    paths: string[],
    identity = currentIdentity()
  ) {
    const result = run("bash", [
      probeScript,
      mode,
      identity.uid,
      identity.gid,
      identity.groups,
      ...paths,
    ]);
    return { ...result, output: result.stdout.trim() };
  }

  test("denied paths check actual read, write, and traverse permissions instead of existence", () => {
    const root = makeTemp("access-probe-perms");
    const noAccess = path.join(root, "no-access");
    fs.writeFileSync(noAccess, "secret");
    fs.chmodSync(noAccess, 0o000);
    expect(runProbe("denied-path", [noAccess]).output).toBe("PROBE_CONFIRMED_DENIED");

    const readable = path.join(root, "readable");
    fs.writeFileSync(readable, "data");
    fs.chmodSync(readable, 0o400);
    expect(runProbe("denied-path", [readable]).output).toContain(`PROBE_ACCESSIBLE ${readable}`);

    const writable = path.join(root, "writable");
    fs.writeFileSync(writable, "data");
    fs.chmodSync(writable, 0o200);
    expect(runProbe("denied-path", [writable]).output).toContain(`PROBE_ACCESSIBLE ${writable}`);

    const executable = path.join(root, "executable");
    fs.writeFileSync(executable, "data");
    fs.chmodSync(executable, 0o100);
    expect(runProbe("denied-path", [executable]).output).toContain(
      `PROBE_ACCESSIBLE ${executable}`
    );

    const directory = path.join(root, "dir");
    fs.mkdirSync(directory);
    fs.chmodSync(directory, 0o000);
    expect(runProbe("denied-path", [directory]).output).toBe("PROBE_CONFIRMED_DENIED");
    fs.chmodSync(directory, 0o700);

    expect(runProbe("denied-path", [noAccess, readable]).output).toContain(
      `PROBE_ACCESSIBLE ${readable}`
    );
  });

  test("readable-path probe distinguishes readable and inaccessible paths", () => {
    const root = makeTemp("access-probe-readable");
    const readable = path.join(root, "readable");
    fs.writeFileSync(readable, "data");
    fs.chmodSync(readable, 0o400);
    expect(runProbe("readable-path", [readable]).output).toBe("PROBE_CONFIRMED_READABLE");
    const unreadable = path.join(root, "unreadable");
    fs.writeFileSync(unreadable, "secret");
    fs.chmodSync(unreadable, 0o000);
    expect(runProbe("readable-path", [unreadable]).output).toBe("PROBE_INACCESSIBLE");
    expect(runProbe("readable-path", [path.join(root, "missing")]).output).toBe("PROBE_INACCESSIBLE");
  });

  test("socket probes distinguish denied, absent, non-socket, and credential failures", () => {
    const root = makeTemp("access-probe-socket");
    const missing = path.join(root, "missing.sock");
    expect(runProbe("socket-denied", [missing]).output).toBe("PROBE_CONFIRMED_DENIED");

    const notSocket = path.join(root, "not-a-socket");
    fs.writeFileSync(notSocket, "regular");
    const nonSocket = runProbe("socket-denied", [notSocket]);
    expect(nonSocket.output).toContain("PROBE_INCONCLUSIVE unexpected_non_socket");

    const identity = currentIdentity();
    const wrongUid = runProbe("denied-path", [missing], {
      ...identity,
      uid: String(Number(identity.uid) + 1),
    });
    expect(wrongUid.output).toContain("PROBE_INCONCLUSIVE credential_uid_mismatch");

    const wrongGid = runProbe("denied-path", [missing], {
      ...identity,
      gid: String(Number(identity.gid) + 1),
    });
    expect(wrongGid.output).toContain("PROBE_INCONCLUSIVE credential_gid_mismatch");

    const wrongGroups = runProbe("denied-path", [missing], {
      ...identity,
      groups: identity.groups === "1234,5678" ? "999" : "1234,5678",
    });
    expect(wrongGroups.output).toContain("PROBE_INCONCLUSIVE credential_groups_mismatch");
  });
});

describe("Docker publisher runtime isolation verifier", () => {
  function makeFakeDockerVerifyBin(root: string) {
    const bin = path.join(root, "docker-verify-bin");
    fs.mkdirSync(bin, { recursive: true });
    const write = (name: string, body: string) => {
      const file = path.join(bin, name);
      fs.writeFileSync(file, body);
      fs.chmodSync(file, 0o755);
    };
    write(
      "id",
      `#!/usr/bin/env bash
set -euo pipefail
case "\${1:-}" in
  -u)
    case "\${2:-}" in
      docker-publisher) echo 1001 ;;
      api-user) echo 2001 ;;
      collector-user) echo 3001 ;;
      workspace-publisher) echo 4001 ;;
      *) echo 1099 ;;
    esac
    ;;
  -g)
    case "\${2:-}" in
      docker-publisher) echo 1003 ;;
      api-user) echo 2003 ;;
      collector-user) echo 3003 ;;
      workspace-publisher) echo 4003 ;;
      *) echo 1099 ;;
    esac
    ;;
  -nG)
    if [[ "\${2:-}" == "workspace-publisher" && "\${FAKE_WORKSPACE_USER_HAS_DOCKER_GROUP:-0}" == "1" ]]; then
      echo "workspace-user docker"
      exit 0
    fi
    if [[ "\${2:-}" == "api-user" && "\${FAKE_API_USER_HAS_DOCKER_GROUP:-0}" == "1" ]]; then
      echo "api-user docker"
      exit 0
    fi
    echo "fixture-groups"
    ;;
  *) echo 1001 ;;
esac
`
    );
    write(
      "getent",
      `#!/usr/bin/env bash
if [[ "\${1:-}" == "group" ]]; then
  case "\${2:-}" in
    docker-bridge) echo "docker-bridge:x:1234:" ;;
    docker) echo "docker:x:999:" ;;
  esac
fi
`
    );
    write(
      "nsenter",
      `#!/usr/bin/env bash
set -euo pipefail
if [[ -n "\${FAKE_NSENTER_LOG:-}" ]]; then
  printf 'nsenter' >> "$FAKE_NSENTER_LOG"
  printf ' %s' "$@" >> "$FAKE_NSENTER_LOG"
  printf '\\n' >> "$FAKE_NSENTER_LOG"
fi
mode=""
for arg in "$@"; do
  if [[ "$arg" == "true" ]]; then
    [[ "\${FAKE_NSENTER_PREFLIGHT_FAIL:-0}" == "1" ]] && exit 1
    exit 0
  fi
  case "$arg" in
    denied-path) mode="denied" ;;
    socket-denied) mode="socket" ;;
  esac
done
if [[ -n "\${FAKE_NSENTER_PROBE_EXIT:-}" ]]; then
  exit "$FAKE_NSENTER_PROBE_EXIT"
fi
if [[ -n "\${FAKE_PROBE_INCONCLUSIVE:-}" ]]; then
  echo "PROBE_INCONCLUSIVE \${FAKE_PROBE_INCONCLUSIVE}"
  exit 0
fi
if [[ "$mode" == "denied" ]]; then
  if [[ "\${FAKE_DENIED_PATH_ACCESSIBLE:-0}" == "1" ]]; then
    echo "PROBE_ACCESSIBLE /srv/pi"
    exit 0
  fi
  echo "PROBE_CONFIRMED_DENIED"
  exit 0
fi
if [[ "$mode" == "socket" ]]; then
  if [[ "\${FAKE_SOCKET_ACCESSIBLE:-0}" == "1" ]]; then
    echo "PROBE_ACCESSIBLE /var/run/docker.sock"
    exit 0
  fi
  echo "PROBE_CONFIRMED_DENIED"
  exit 0
fi
echo "PROBE_INCONCLUSIVE unknown_mode"
exit 0
`
    );
    write(
      "setpriv",
      `#!/usr/bin/env bash
exit "\${FAKE_SETPRIV_PROBE_RC:-7}"
`
    );
    write("curl", "#!/usr/bin/env bash\nexit 7\n");
    return bin;
  }

  function statusText(overrides: Record<string, string> = {}) {
    const fields: Record<string, string> = {
      Uid: "1001\t1001\t1001\t1001",
      Gid: "1234\t1234\t1234\t1234",
      Groups: "999",
      CapInh: "0000000000000000",
      CapPrm: "0000000000000000",
      CapEff: "0000000000000000",
      CapBnd: "0000000000000000",
      CapAmb: "0000000000000000",
      NoNewPrivs: "1",
      ...overrides,
    };
    return Object.entries(fields)
      .map(([key, value]) => `${key}:\t${value}`)
      .join("\n") + "\n";
  }

  function serviceStatusText(
    uid: string,
    gid: string,
    groups: string,
    overrides: Record<string, string> = {}
  ) {
    return statusText({
      Uid: `${uid}\t${uid}\t${uid}\t${uid}`,
      Gid: `${gid}\t${gid}\t${gid}\t${gid}`,
      Groups: groups,
      CapInh: "0000000000000000",
      CapPrm: "0000000000000000",
      CapEff: "0000000000000000",
      CapBnd: "0000000000000000",
      CapAmb: "0000000000000000",
      NoNewPrivs: "1",
      ...overrides,
    });
  }

  function runDockerVerifier(
    envOverrides: Record<string, string> = {},
    statusOverrides: Record<string, string> = {},
    serviceOverrides: Partial<Record<"api" | "collector" | "workspace", Record<string, string>>> = {}
  ) {
    const root = makeTemp("docker-verifier");
    const procRoot = path.join(root, "proc");
    const writeStatus = (pid: string, content: string) => {
      const pidDir = path.join(procRoot, pid);
      fs.mkdirSync(pidDir, { recursive: true });
      fs.writeFileSync(path.join(pidDir, "status"), content);
    };
    writeStatus("5151", statusText(statusOverrides));
    writeStatus(
      "5152",
      serviceStatusText("2001", "2003", "5001 5002", serviceOverrides.api ?? {})
    );
    writeStatus(
      "5153",
      serviceStatusText("3001", "3003", "6001", serviceOverrides.collector ?? {})
    );
    writeStatus(
      "5154",
      serviceStatusText("4001", "4003", "", serviceOverrides.workspace ?? {})
    );
    const bin = makeFakeDockerVerifyBin(root);
    return runScript(
      "verify-docker-publisher-isolation.sh",
      [
        "--pid",
        "5151",
        "--api-pid",
        "5152",
        "--collector-pid",
        "5153",
        "--workspace-publisher-pid",
        "5154",
        "--proc-root",
        procRoot,
        "--publisher-user",
        "docker-publisher",
        "--bridge-group",
        "docker-bridge",
        "--collector-user",
        "collector-user",
        "--api-user",
        "api-user",
        "--workspace-publisher-user",
        "workspace-publisher",
        "--human-home",
        "/home/moto",
      ],
      { PATH: `${bin}:${process.env.PATH ?? ""}`, ...envOverrides }
    );
  }

  test("accepts isolated Docker publisher with only docker supplementary group", () => {
    const result = runDockerVerifier();
    expect(result.code).toBe(0);
    expect(result.stdout).toContain("Docker publisher isolation verification passed");
    expect(result.stdout).toContain("docker_group_only=yes");
    expect(result.stdout).toContain("unauthorized_socket_access=denied");
  });

  test("rejects accessible denied paths and unauthorized Docker socket access", () => {
    const pathAccessible = runDockerVerifier({ FAKE_DENIED_PATH_ACCESSIBLE: "1" });
    expect(pathAccessible.code).not.toBe(0);
    expect(pathAccessible.stderr).toContain("denied path");
    const socketAccessible = runDockerVerifier({ FAKE_SOCKET_ACCESSIBLE: "1" });
    expect(socketAccessible.code).not.toBe(0);
    expect(socketAccessible.stderr).toContain("can access Docker socket");
    const namespaceFailure = runDockerVerifier({ FAKE_NSENTER_PREFLIGHT_FAIL: "1" });
    expect(namespaceFailure.code).not.toBe(0);
    expect(namespaceFailure.stderr).toContain("cannot enter Docker publisher mount namespace");
    const probeFailure = runDockerVerifier({ FAKE_NSENTER_PROBE_EXIT: "125" });
    expect(probeFailure.code).not.toBe(0);
    expect(probeFailure.stderr).toContain("probe execution failure");
    const inconclusive = runDockerVerifier({
      FAKE_PROBE_INCONCLUSIVE: "credential_gid_mismatch expected=1234 observed=9999",
    });
    expect(inconclusive.code).not.toBe(0);
    expect(inconclusive.stderr).toContain("inconclusive Docker publisher denied path probe result");
  });

  test("runs probes with verified credentials, actual groups, and service namespaces", () => {
    const root = makeTemp("docker-verifier-log");
    const log = path.join(root, "nsenter.log");
    const result = runDockerVerifier({ FAKE_NSENTER_LOG: log });
    expect(result.code).toBe(0);
    const lines = fs.readFileSync(log, "utf8").trim().split("\n");
    const probeLines = lines.filter((line) => line.includes("bash -s --"));
    const publisherProbe = probeLines.find((line) => line.includes("--target 5151"));
    expect(publisherProbe).toBeDefined();
    expect(publisherProbe).toContain("--reuid 1001 --regid 1234 --groups 999");
    expect(publisherProbe).not.toContain("--clear-groups");
    expect(publisherProbe).toContain("denied-path");

    const apiProbe = probeLines.find((line) => line.includes("--target 5152"));
    expect(apiProbe).toContain("--reuid 2001 --regid 2003 --groups 5001,5002");
    expect(apiProbe).toContain("socket-denied");

    const collectorProbe = probeLines.find((line) => line.includes("--target 5153"));
    expect(collectorProbe).toContain("--reuid 3001 --regid 3003 --groups 6001");

    const workspaceProbe = probeLines.find((line) => line.includes("--target 5154"));
    expect(workspaceProbe).toContain("--reuid 4001 --regid 4003 --clear-groups");
    expect(workspaceProbe).not.toContain("--groups");
  });

  test("preserves publisher bridge group while passing actual Docker group to probes", () => {
    const root = makeTemp("docker-verifier-groups-log");
    const log = path.join(root, "nsenter.log");
    const result = runDockerVerifier(
      { FAKE_NSENTER_LOG: log },
      { Groups: "999\t1234" }
    );
    expect(result.code).toBe(0);
    const lines = fs.readFileSync(log, "utf8").trim().split("\n");
    const publisherProbe = lines.find(
      (line) => line.includes("--target 5151") && line.includes("bash -s --")
    );
    expect(publisherProbe).toContain("--groups 999,1234");
    expect(publisherProbe).not.toContain("--clear-groups");
  });

  test("does not reject workspace owner for configured Docker group but rejects runtime/API privilege", () => {
    const workspaceOwner = runDockerVerifier({ FAKE_WORKSPACE_USER_HAS_DOCKER_GROUP: "1" });
    expect(workspaceOwner.code).toBe(0);

    const apiUser = runDockerVerifier({ FAKE_API_USER_HAS_DOCKER_GROUP: "1" });
    expect(apiUser.code).not.toBe(0);
    expect(apiUser.stderr).toContain("api user has forbidden docker group membership");

    const liveApiDocker = runDockerVerifier({}, {}, { api: { Groups: "999" } });
    expect(liveApiDocker.code).not.toBe(0);
    expect(liveApiDocker.stderr).toContain("api runtime process has forbidden Docker GID 999");
  });

  test("parses realistic procfs Groups whitespace into separate numeric GID tokens", () => {
    const variants = [
      "999",
      "999\t1234",
      "999 1234",
      "\t999\t 1234 \t",
      "   999   1234   ",
      "1234\t999",
    ];
    for (const groups of variants) {
      const result = runDockerVerifier({}, { Groups: groups });
      expect(result.code, `Groups=${JSON.stringify(groups)}: ${result.stderr}`).toBe(0);
    }
  });

  test("rejects missing, unexpected, concatenated, and non-numeric Groups tokens", () => {
    const cases: [string, string][] = [
      ["", "has no supplementary GIDs"],
      ["1234", "expected Docker GID 999"],
      ["999\t1234\t2000", "unexpected supplementary GID 2000"],
      ["999 963969", "unexpected supplementary GID 963969"],
      ["999\tnot-a-gid", "non-numeric supplementary GID token"],
    ];
    for (const [groups, expected] of cases) {
      const result = runDockerVerifier({}, { Groups: groups });
      expect(result.code).not.toBe(0);
      expect(result.stderr).toContain(expected);
    }
  });

  test("fails closed on unexpected groups, capabilities, NoNewPrivs, or wrong identity", () => {
    const cases: [Record<string, string>, string][] = [
      [{ Groups: "999 1234 2000" }, "unexpected supplementary GID"],
      [{ Groups: "" }, "no supplementary GIDs"],
      [{ CapEff: "0000000000000001" }, "CapEff"],
      [{ NoNewPrivs: "0" }, "NoNewPrivs"],
      [{ Gid: "0\t0\t0\t0" }, "Gid"],
    ];
    for (const [overrides, expected] of cases) {
      const result = runDockerVerifier({}, overrides);
      expect(result.code).not.toBe(0);
      expect(result.stderr).toContain(expected);
    }
  });
});

describe("production unit Docker group policy helper", () => {
  test("matches only exact docker group tokens and ignores bridge group names", () => {
    const root = makeTemp("unit-docker-group-policy");
    const writeUnit = (name: string, content: string) => {
      const file = path.join(root, name);
      fs.writeFileSync(file, content);
      return file;
    };
    const helper = path.join(SCRIPTS, "unit-grants-docker-group.sh");
    const allowedBridge = writeUnit(
      "bridge.conf",
      "[Service]\nSupplementaryGroups=moto-dev-center-workspace moto-dev-center-docker\n"
    );
    expect(run("bash", [helper, allowedBridge]).code).toBe(1);

    const exactSupplementary = writeUnit(
      "exact-supp.conf",
      "[Service]\nSupplementaryGroups=moto-dev-center-workspace docker\n"
    );
    expect(run("bash", [helper, exactSupplementary]).code).toBe(0);

    const exactDockerOnly = writeUnit("exact-only.conf", "[Service]\nSupplementaryGroups=docker\n");
    expect(run("bash", [helper, exactDockerOnly]).code).toBe(0);

    const exactGroup = writeUnit("group.conf", "[Service]\nGroup=docker\n");
    expect(run("bash", [helper, exactGroup]).code).toBe(0);

    const prefixGroup = writeUnit("prefix.conf", "[Service]\nGroup=moto-dev-center-docker\n");
    expect(run("bash", [helper, prefixGroup]).code).toBe(1);

    const secondLine = writeUnit(
      "second-line.conf",
      "[Service]\nSupplementaryGroups=moto-dev-center-workspace\nSupplementaryGroups=docker\n"
    );
    expect(run("bash", [helper, secondLine]).code).toBe(0);
  });

  test("production verifier allows Docker group only for dedicated Docker publisher", () => {
    const deploySource = fs.readFileSync(path.join(SCRIPTS, "deploy-production.sh"), "utf8");
    expect(deploySource).toContain("unit-grants-docker-group.sh");
    expect(deploySource).toContain('for protected_unit in "$UNIT_API" "$UNIT_COLLECTOR" "$UNIT_PUBLISHER"');
    expect(deploySource).not.toContain("grep -Eq '^SupplementaryGroups=.*\\bdocker\\b|^Group=docker'");
  });
});

describe("dedicated AI usage publisher deployment", () => {
  test("defaults disabled, validates manual provider prerequisites, renders isolation, and preserves state on disable", () => {
    const root = makeTemp("ai-usage-hybrid");
    const sourceRoot = makeTemp("ai-usage-hybrid-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "hyb111").code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const aiDir = path.join(root, "ai-runtime");
    const stateDir = path.join(root, "ai-state");
    const localDir = path.join(root, "ai-local");
    const credentialDir = path.join(root, "credentials");
    const credentialFile = path.join(credentialDir, "opencode-api-key");
    const codexBin = path.join(root, "codex-mock");
    fs.mkdirSync(credentialDir, { recursive: true });
    fs.chmodSync(credentialDir, 0o700);
    fs.writeFileSync(credentialFile, "test-only-not-a-real-key\n");
    fs.chmodSync(credentialFile, 0o640);
    fs.writeFileSync(codexBin, "#!/bin/sh\nexit 0\n");
    fs.chmodSync(codexBin, 0o755);
    const env = admin.env(root, {
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: aiDir,
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: stateDir,
      MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: localDir,
      MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: credentialFile,
      MOTO_AI_USAGE_CODEX_BIN: codexBin
    });
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        path.join(sourceRoot, "opt"),
        "--release",
        "1.0.0-hyb111",
        "--no-start",
      ],
      env
    );
    expect(install.code).toBe(0);
    const envPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "ai-usage-publisher.env");
    const defaultEnv = fs.readFileSync(envPath, "utf8");
    expect(defaultEnv).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(defaultEnv).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(defaultEnv).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(defaultEnv).toContain(`MOTO_AI_USAGE_STATE_DIR=${stateDir}`);
    const aiUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-ai-usage-publisher.service"),
      "utf8"
    );
    expect(aiUnit).toContain(`User=${humanUser}`);
    expect(aiUnit).toContain("ProtectHome=yes");
    expect(aiUnit).toContain("CapabilityBoundingSet=\n");
    expect(aiUnit).toContain("StateDirectory=moto-dev-center-ai-usage");
    expect(aiUnit).toContain("RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX");
    expect(aiUnit).not.toContain("docker.sock");
    const publisherRelease = path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-hyb111");
    expect(fs.existsSync(path.join(publisherRelease, "bin", "moto-ai-usage-publisher"))).toBe(true);
    const manifest = JSON.parse(fs.readFileSync(path.join(publisherRelease, "release.json"), "utf8"));
    expect(manifest.has_ai_usage_publisher).toBe(true);
    expect(manifest.components).toContain("ai_usage_publisher");

    const status = runScript("deploy-production.sh", ["status"], env);
    expect(status.code).toBe(0);
    expect(status.stdout).toContain("ai_usage_opencode_enabled=false");
    expect(status.stdout).toContain(`ai_usage_metadata_dir=${aiDir}`);

    // Unsafe/missing manual prerequisites fail closed before writing env.
    const missingCredential = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      { ...env, MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: path.join(root, "missing-key") }
    );
    expect(missingCredential.code).not.toBe(0);
    expect(fs.readFileSync(envPath, "utf8")).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    const insecureLocal = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-local", "--no-start"],
      env
    );
    expect(insecureLocal.code).not.toBe(0);
    expect(insecureLocal.stderr).toContain("Local Pi input directory must be manually provisioned");

    // Provision owner-only local input dir (restricted group) and enable all adapters.
    fs.mkdirSync(localDir, { recursive: true });
    fs.chmodSync(localDir, 0o750);
    const enable = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--enable-ai-usage-opencode",
        "--enable-ai-usage-chatgpt",
        "--enable-ai-usage-local",
        "--ai-usage-credential-file",
        credentialFile,
        "--no-start",
      ],
      env
    );
    expect(enable.code).toBe(0);
    const enabledEnv = fs.readFileSync(envPath, "utf8");
    expect(enabledEnv).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(enabledEnv).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expect(enabledEnv).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=true");
    expect(enabledEnv).toContain("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=opencode-api-key");
    expect(enabledEnv).toContain(`MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE=${credentialFile}`);
    const enabledAiUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-ai-usage-publisher.service"),
      "utf8"
    );
    expect(enabledAiUnit).toContain(`LoadCredential=opencode-api-key:${credentialFile}`);
    expect(enabledAiUnit).not.toContain(`MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=${credentialFile}`);
    const collectorUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"),
      "utf8"
    );
    expect(collectorUnit).toContain(`SupplementaryGroups=moto-dev-center-workspace ${primaryGroup}`);
    expect(collectorUnit).toContain(`ReadOnlyPaths=${env.MOTO_DEPLOY_ROOT} /run/moto-dev-center-workspace ${aiDir}`);
    expect(collectorUnit).toContain("ProtectHome=yes");
    expect(collectorUnit).not.toContain("docker.sock");
    expect(collectorUnit).not.toMatch(/SupplementaryGroups=.*docker/);

    // Disablement preserves state/credential/local input and removes collector AI bridge access.
    const marker = path.join(stateDir, "usage.sqlite3");
    fs.mkdirSync(stateDir, { recursive: true });
    fs.chmodSync(stateDir, 0o700);
    fs.writeFileSync(marker, "history");
    const disable = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--disable-ai-usage-opencode",
        "--disable-ai-usage-chatgpt",
        "--disable-ai-usage-local",
        "--no-start",
      ],
      env
    );
    expect(disable.code).toBe(0);
    const disabledEnv = fs.readFileSync(envPath, "utf8");
    expect(disabledEnv).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(disabledEnv).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(disabledEnv).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(fs.readFileSync(marker, "utf8")).toBe("history");
    expect(fs.existsSync(localDir)).toBe(true);
    expect(fs.existsSync(credentialFile)).toBe(true);
    const disabledCollectorUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-collector.service"),
      "utf8"
    );
    expect(disabledCollectorUnit).not.toContain(aiDir);
    const disabledAiUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-ai-usage-publisher.service"),
      "utf8"
    );
    expect(disabledAiUnit).not.toContain("LoadCredential=");
    expect(disabledAiUnit).not.toContain(credentialFile);

    // Upgrade preserves disabled/provider state and rollback to release without AI publisher disables it safely.
    const legacyRelease = path.join(env.MOTO_DEPLOY_ROOT, "releases", "0.9.0-leg111");
    fs.cpSync(publisherRelease, legacyRelease, { recursive: true });
    fs.rmSync(path.join(legacyRelease, "bin", "moto-ai-usage-publisher"));
    const sums = fs
      .readFileSync(path.join(legacyRelease, "SHA256SUMS"), "utf8")
      .split("\n")
      .filter((line) => !line.includes("moto-ai-usage-publisher"))
      .join("\n");
    fs.writeFileSync(path.join(legacyRelease, "SHA256SUMS"), sums);
    const rollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "0.9.0-leg111", "--no-start"],
      env
    );
    expect(rollback.code).toBe(0);
    expect(rollback.stdout).toContain("AI usage publisher disabled");
    expect(fs.existsSync(marker)).toBe(true);
    expect(fs.existsSync(credentialFile)).toBe(true);

    // Uninstall removes deployment-owned unit/runtime artifacts but preserves state, credentials, local input.
    const uninstall = runScript("deploy-production.sh", ["uninstall"], env);
    expect(uninstall.code).toBe(0);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-ai-usage-publisher.service"))).toBe(false);
    expect(fs.existsSync(marker)).toBe(true);
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.existsSync(localDir)).toBe(true);
  });

  test("independent provider opt-in, prerequisite fail-closed, upgrade preservation, failed-upgrade rollback, and credential isolation", () => {
    const root = makeTemp("ai-usage-audit");
    const artifact = makeTemp("ai-usage-audit-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", "aud111").code).toBe(0);
    expect(packageRelease(artifact, "2.0.0", "aud222").code).toBe(0);
    const artifactEnv = testEnv(artifact);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const aiDir = path.join(root, "ai-runtime");
    const stateDir = path.join(root, "ai-state");
    const localDir = path.join(root, "ai-local");
    const credentialDir = path.join(root, "credentials");
    const credentialFile = path.join(credentialDir, "opencode-api-key");
    const codexBin = path.join(root, "codex-mock");
    fs.mkdirSync(credentialDir, { recursive: true });
    fs.chmodSync(credentialDir, 0o700);
    fs.writeFileSync(credentialFile, "synthetic-only-not-a-real-key\n");
    fs.chmodSync(credentialFile, 0o640);
    fs.writeFileSync(codexBin, "#!/bin/sh\nexit 0\n");
    fs.chmodSync(codexBin, 0o755);
    const env = admin.env(root, {
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: aiDir,
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: stateDir,
      MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: localDir,
      MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: credentialFile,
      MOTO_AI_USAGE_CODEX_BIN: codexBin
    });
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-aud111",
        "--no-start",
      ],
      env
    );
    expect(install.code).toBe(0);
    const envPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "ai-usage-publisher.env");
    const collectorEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    const unitDir = env.MOTO_DEPLOY_SYSTEMD_DIR;
    const unit = (name: string) => fs.readFileSync(path.join(unitDir, name), "utf8");
    const aiEnv = () => fs.readFileSync(envPath, "utf8");
    const collectorEnv = () => fs.readFileSync(collectorEnvPath, "utf8");
    const humanUid = run("id", ["-u", humanUser]).stdout.trim();
    const credentialIsolationPaths = [credentialFile, stateDir, localDir];

    // Service isolation and credential boundary: only the dedicated publisher gets AI credentials/state/local config.
    const apiUnit = unit("moto-dev-center-api.service");
    const collectorUnit = unit("moto-dev-center-collector.service");
    const workspaceUnit = unit("moto-dev-center-workspace-publisher.service");
    const dockerUnit = unit("moto-dev-center-docker-publisher.service");
    const aiUnit = unit("moto-dev-center-ai-usage-publisher.service");
    for (const forbidden of credentialIsolationPaths) {
      expect(apiUnit).not.toContain(forbidden);
      expect(collectorUnit).not.toContain(forbidden);
      expect(workspaceUnit).not.toContain(forbidden);
      expect(dockerUnit).not.toContain(forbidden);
    }
    expect(aiUnit).not.toContain(credentialFile);
    expect(aiUnit).not.toContain(stateDir);
    expect(aiUnit).toContain(`ReadOnlyPaths=-${localDir} -/run/moto-dev-center-workspace`);
    for (const [name, content] of [
      ["API", fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"), "utf8")],
      ["collector", fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"), "utf8")],
      ["workspace publisher", fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env"), "utf8")],
      ["Docker publisher", fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "docker-publisher.env"), "utf8")]
    ] as [string, string][]) {
      expect(content, name).not.toContain("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE");
      expect(content, name).not.toContain("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE");
      expect(content, name).not.toContain("MOTO_AI_USAGE_STATE_DIR");
      expect(content, name).not.toContain("MOTO_AI_USAGE_LOCAL_DIR");
      expect(content, name).not.toContain("MOTO_AI_USAGE_CODEX_HOME");
    }
    expect(fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"), "utf8")).not.toContain(aiDir);
    expect(fs.readFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"), "utf8")).not.toContain(envPath);
    expect(aiUnit).toMatch(/InaccessiblePaths=.*\/home\/.*\/\.ssh/);
    expect(aiUnit).toContain("-/srv/pi");
    expect(aiUnit).toContain("-/run/moto-dev-center");
    expect(aiUnit).toContain("-/run/moto-dev-center-docker");
    const aiUnitDirectives = aiUnit
      .split("\n")
      .filter((line) => !line.trimStart().startsWith("#"))
      .join("\n");
    expect(aiUnitDirectives).not.toMatch(/docker\.sock|tmux|SSH_AUTH_SOCK|moto-dev-center-collector\.sock/);
    expect(apiUnit).not.toContain("AI_USAGE");
    expect(collectorUnit).not.toContain(aiDir);
    expect(collectorUnit).not.toContain("MOTO_AI_USAGE");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_DIR=\n");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_GROUP=\n");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_OWNER_UID=\n");

    // Independent enablement: enabling one provider keeps the others disabled and collector sees only bridge access.
    fs.mkdirSync(localDir, { recursive: true });
    fs.chmodSync(localDir, 0o750);
    const enableOpenCode = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      env
    );
    if (enableOpenCode.code !== 0) console.error("ENABLE_OPENCODE_STDERR:", enableOpenCode.stderr, enableOpenCode.stdout);
    expect(enableOpenCode.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_CREDENTIAL_FILE=opencode-api-key");
    expect(aiEnv()).toContain(`MOTO_AI_USAGE_OPENCODE_CREDENTIAL_SOURCE=${credentialFile}`);
    expect(unit("moto-dev-center-ai-usage-publisher.service")).toContain(
      `LoadCredential=opencode-api-key:${credentialFile}`
    );
    expect(unit("moto-dev-center-collector.service")).toContain(aiDir);
    expect(collectorEnv()).toContain(`MOTO_AI_USAGE_METADATA_DIR=${aiDir}`);
    expect(collectorEnv()).toContain(`MOTO_AI_USAGE_METADATA_GROUP=${primaryGroup}`);
    expect(collectorEnv()).toContain(`MOTO_AI_USAGE_METADATA_OWNER_UID=${humanUid}`);
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_STALE_AFTER_SECS=30");
    expect(runScript("deploy-production.sh", ["configure", "--disable-ai-usage-opencode", "--no-start"], env).code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(unit("moto-dev-center-collector.service")).not.toContain(aiDir);
    expect(unit("moto-dev-center-ai-usage-publisher.service")).not.toContain("LoadCredential=");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_DIR=\n");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_GROUP=\n");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_OWNER_UID=\n");

    const enableChatGpt = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-chatgpt", "--no-start"],
      env
    );
    expect(enableChatGpt.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(collectorEnv()).toContain(`MOTO_AI_USAGE_METADATA_DIR=${aiDir}`);
    expect(runScript("deploy-production.sh", ["configure", "--disable-ai-usage-chatgpt", "--no-start"], env).code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_DIR=\n");

    const enableLocal = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-local", "--no-start"],
      env
    );
    expect(enableLocal.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=true");
    expect(runScript("deploy-production.sh", ["configure", "--disable-ai-usage-local", "--no-start"], env).code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");

    // Missing/insecure manual prerequisites fail closed without mutating env enablement.
    fs.chmodSync(credentialFile, 0o644);
    const insecureCredential = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      env
    );
    expect(insecureCredential.code).not.toBe(0);
    expect(insecureCredential.stderr).toContain("restricted mode 0640 or 0400");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    fs.chmodSync(credentialFile, 0o640);
    const credLink = path.join(credentialDir, "opencode-link");
    fs.symlinkSync(credentialFile, credLink);
    const symlinkCredential = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--ai-usage-credential-file", credLink, "--no-start"],
      env
    );
    expect(symlinkCredential.code).not.toBe(0);
    expect(symlinkCredential.stderr.toLowerCase()).toContain("symlink");
    fs.rmSync(credLink);
    fs.rmSync(credentialFile);
    const missingCredential = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--no-start"],
      env
    );
    expect(missingCredential.code).not.toBe(0);
    expect(missingCredential.stderr).toContain("missing or a symlink");
    fs.writeFileSync(credentialFile, "synthetic-only-not-a-real-key\n");
    fs.chmodSync(credentialFile, 0o640);
    fs.rmSync(codexBin);
    const missingCodex = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-chatgpt", "--no-start"],
      env
    );
    expect(missingCodex.code).not.toBe(0);
    expect(missingCodex.stderr).toContain("missing or not executable");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    fs.writeFileSync(codexBin, "#!/bin/sh\nexit 0\n");
    fs.chmodSync(codexBin, 0o755);
    fs.chmodSync(localDir, 0o755);
    const insecureLocalMode = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-local", "--no-start"],
      env
    );
    expect(insecureLocalMode.code).not.toBe(0);
    expect(insecureLocalMode.stderr).toContain("mode 0750");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    fs.chmodSync(localDir, 0o750);

    // Enable all adapters, then verify failed upgrade rollback and successful upgrade preserve config/state.
    const enableAll = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--enable-ai-usage-opencode",
        "--enable-ai-usage-chatgpt",
        "--enable-ai-usage-local",
        "--no-start",
      ],
      env
    );
    expect(enableAll.code).toBe(0);
    const enabledEnv = aiEnv();
    expect(enabledEnv).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(enabledEnv).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expect(enabledEnv).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=true");
    const enabledCollectorEnv = collectorEnv();
    expect(enabledCollectorEnv).toContain(`MOTO_AI_USAGE_METADATA_DIR=${aiDir}`);
    expect(enabledCollectorEnv).toContain(`MOTO_AI_USAGE_METADATA_OWNER_UID=${humanUid}`);
    const marker = path.join(stateDir, "usage.sqlite3");
    fs.mkdirSync(stateDir, { recursive: true });
    fs.chmodSync(stateDir, 0o700);
    fs.writeFileSync(marker, "persistent-private-history");
    const beforeFailedCurrent = fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"));
    const failEnv = admin.env(root, {
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: aiDir,
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: stateDir,
      MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: localDir,
      MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: credentialFile,
      MOTO_AI_USAGE_CODEX_BIN: codexBin,
      FAKE_SYSTEMD_ANALYZE_FAIL: "1"
    });
    const failedUpgrade = runScript(
      "deploy-production.sh",
      [
        "upgrade",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-aud222",
        "--no-start",
      ],
      failEnv
    );
    expect(failedUpgrade.code).not.toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(beforeFailedCurrent);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-aud222"))).toBe(false);
    expect(aiEnv()).toBe(enabledEnv);
    expect(collectorEnv()).toBe(enabledCollectorEnv);
    expect(fs.readFileSync(marker, "utf8")).toBe("persistent-private-history");
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.existsSync(localDir)).toBe(true);

    const upgrade = runScript(
      "deploy-production.sh",
      [
        "upgrade",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "2.0.0-aud222",
        "--no-start",
      ],
      env
    );
    expect(upgrade.code).toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe("releases/2.0.0-aud222");
    expect(aiEnv()).toBe(enabledEnv);
    expect(fs.readFileSync(marker, "utf8")).toBe("persistent-private-history");
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.existsSync(localDir)).toBe(true);
    const upgradedCollector = unit("moto-dev-center-collector.service");
    expect(upgradedCollector).toContain(aiDir);
    expect(upgradedCollector).not.toContain(credentialFile);
    expect(upgradedCollector).not.toContain(stateDir);
    expect(upgradedCollector).not.toContain(localDir);
    expect(collectorEnv()).toBe(enabledCollectorEnv);
    const upgradedAi = unit("moto-dev-center-ai-usage-publisher.service");
    expect(upgradedAi).toContain("ExecStart=" + env.MOTO_DEPLOY_ROOT + "/current/bin/moto-ai-usage-publisher");
    expect(upgradedAi).toContain(`LoadCredential=opencode-api-key:${credentialFile}`);

    // Legacy rollback disables active AI usage safely while preserving private state/credentials/local input.
    const legacyDir = path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.5.0-legacy");
    fs.cpSync(path.join(env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-aud222"), legacyDir, { recursive: true });
    fs.rmSync(path.join(legacyDir, "bin", "moto-ai-usage-publisher"));
    const legacySums = fs
      .readFileSync(path.join(legacyDir, "SHA256SUMS"), "utf8")
      .split("\n")
      .filter((line) => !line.includes("moto-ai-usage-publisher"))
      .join("\n");
    fs.writeFileSync(path.join(legacyDir, "SHA256SUMS"), legacySums);
    const legacyRollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.5.0-legacy", "--no-start"],
      env
    );
    expect(legacyRollback.code).toBe(0);
    expect(legacyRollback.stdout).toContain("AI usage publisher disabled");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_DIR=\n");
    expect(unit("moto-dev-center-collector.service")).not.toContain(aiDir);
    expect(unit("moto-dev-center-ai-usage-publisher.service")).not.toContain("LoadCredential=");
    expect(fs.readFileSync(marker, "utf8")).toBe("persistent-private-history");
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.existsSync(localDir)).toBe(true);
  }, 30000);

  test("configure applies effective provider changes, skips idempotent restarts, disables final integration, and rolls back restart failure", () => {
    const root = makeTemp("ai-usage-reload");
    const artifact = makeTemp("ai-usage-reload-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", "rel111").code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const aiDir = path.join(root, "ai-runtime");
    const stateDir = path.join(root, "ai-state");
    const localDir = path.join(root, "ai-local");
    const credentialDir = path.join(root, "credentials");
    const credentialFile = path.join(credentialDir, "opencode-api-key");
    const codexBin = path.join(root, "codex-mock");
    fs.mkdirSync(credentialDir, { recursive: true });
    fs.chmodSync(credentialDir, 0o700);
    fs.writeFileSync(credentialFile, "reload-test-not-a-real-key\n");
    fs.chmodSync(credentialFile, 0o640);
    fs.writeFileSync(codexBin, "#!/bin/sh\nexit 0\n");
    fs.chmodSync(codexBin, 0o755);
    fs.mkdirSync(localDir, { recursive: true });
    fs.chmodSync(localDir, 0o750);
    fs.mkdirSync(stateDir, { recursive: true });
    fs.chmodSync(stateDir, 0o700);
    const marker = path.join(stateDir, "usage.sqlite3");
    fs.writeFileSync(marker, "persistent-history");
    const env = admin.env(root, {
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: aiDir,
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: stateDir,
      MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: localDir,
      MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: credentialFile,
      MOTO_AI_USAGE_CODEX_BIN: codexBin
    });
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        path.join(artifact, "opt"),
        "--release",
        "1.0.0-rel111",
        "--no-start",
      ],
      env
    );
    expect(install.code).toBe(0);
    const envPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "ai-usage-publisher.env");
    const collectorEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    const unitDir = env.MOTO_DEPLOY_SYSTEMD_DIR;
    const aiUnitPath = path.join(unitDir, "moto-dev-center-ai-usage-publisher.service");
    const collectorUnitPath = path.join(unitDir, "moto-dev-center-collector.service");
    const aiEnv = () => fs.readFileSync(envPath, "utf8");
    const collectorEnv = () => fs.readFileSync(collectorEnvPath, "utf8");
    const runtimeLines = () => {
      const file = path.join(root, "proc", "7001", "environ");
      return fs
        .readFileSync(file)
        .toString("utf8")
        .split("\0")
        .filter((line) => line.startsWith("MOTO_AI_USAGE_"))
        .sort();
    };
    const savedLines = (content: string) =>
      content
        .split("\n")
        .filter((line) => line.startsWith("MOTO_AI_USAGE_"))
        .sort();
    const expectEffective = () => {
      expect(runtimeLines()).toEqual(savedLines(aiEnv()));
    };
    const serviceState = (kind: "enabled" | "active") =>
      fs
        .readFileSync(path.join(root, "systemctl-state", `moto-dev-center-ai-usage-publisher.service.${kind}`), "utf8")
        .trim();
    const configure = (args: string[], extra: Record<string, string> = {}) =>
      runScript("deploy-production.sh", ["configure", ...args], { ...env, ...extra });

    // OpenCode active, then enable ChatGPT: runtime must reflect both providers immediately.
    const enableOpenCode = configure(["--enable-ai-usage-opencode"]);
    expect(enableOpenCode.code).toBe(0);
    expect(enableOpenCode.stdout).toContain("effective runtime verified");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(serviceState("enabled")).toBe("enabled");
    expect(serviceState("active")).toBe("active");
    expectEffective();

    // Idempotent configuration must not restart the publisher or collector.
    const logBeforeIdempotent = fakeLog(root);
    const idempotent = configure(["--enable-ai-usage-opencode"]);
    expect(idempotent.code).toBe(0);
    expect(idempotent.stdout).toContain("configuration unchanged");
    const idempotentLog = fakeLog(root).slice(logBeforeIdempotent.length);
    expect(idempotentLog).not.toContain("systemctl restart");
    expect(idempotentLog).not.toContain("systemctl daemon-reload");
    expect(idempotentLog).not.toContain("systemctl disable");
    expectEffective();

    const logBeforeChatGpt = fakeLog(root);
    const enableChatGpt = configure(["--enable-ai-usage-chatgpt"]);
    expect(enableChatGpt.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    const chatGptLog = fakeLog(root).slice(logBeforeChatGpt.length);
    expect(chatGptLog).toContain("systemctl restart moto-dev-center-ai-usage-publisher.service");
    expect(chatGptLog).not.toContain("systemctl restart moto-dev-center-collector.service");
    expect(serviceState("active")).toBe("active");
    expectEffective();
    expect(fs.readFileSync(marker, "utf8")).toBe("persistent-history");
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.existsSync(localDir)).toBe(true);

    // Disable one provider while another remains active.
    const disableChatGpt = configure(["--disable-ai-usage-chatgpt"]);
    expect(disableChatGpt.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(serviceState("active")).toBe("active");
    expectEffective();

    // Enable local Pi while a provider is active.
    const enableLocal = configure(["--enable-ai-usage-local"]);
    expect(enableLocal.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=true");
    expect(serviceState("active")).toBe("active");
    expectEffective();

    // Disable the final integration: publisher is disabled/inactive and collector bridge removed.
    const disableFinal = configure(["--disable-ai-usage-opencode", "--disable-ai-usage-local"]);
    expect(disableFinal.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(collectorEnv()).toContain("MOTO_AI_USAGE_METADATA_DIR=\n");
    expect(fs.readFileSync(collectorUnitPath, "utf8")).not.toContain(aiDir);
    expect(serviceState("enabled")).toBe("disabled");
    expect(serviceState("active")).toBe("inactive");
    expect(fakeLog(root)).toContain("systemctl disable --now moto-dev-center-ai-usage-publisher.service");
    expect(fs.readFileSync(marker, "utf8")).toBe("persistent-history");
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.existsSync(localDir)).toBe(true);

    // ChatGPT active, then enable OpenCode: runtime reloads with both providers enabled.
    const enableChatGptOnly = configure(["--enable-ai-usage-chatgpt"]);
    expect(enableChatGptOnly.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=false");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expect(serviceState("active")).toBe("active");
    expectEffective();
    const enableOpenCodeAfterChatGpt = configure(["--enable-ai-usage-opencode"]);
    expect(enableOpenCodeAfterChatGpt.code).toBe(0);
    expect(aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expectEffective();

    // Restart failure rolls back saved env, units, collector bridge, runtime, and persistent state.
    expect(configure(["--disable-ai-usage-chatgpt"]).code).toBe(0);
    expectEffective();
    const beforeFailedEnv = aiEnv();
    const beforeFailedCollectorEnv = collectorEnv();
    const beforeFailedAiUnit = fs.readFileSync(aiUnitPath, "utf8");
    const beforeFailedCollectorUnit = fs.readFileSync(collectorUnitPath, "utf8");
    const beforeFailedRuntime = runtimeLines();
    const logBeforeFailure = fakeLog(root);
    const failedConfigure = configure(["--enable-ai-usage-chatgpt"], {
      FAKE_SYSTEMCTL_RESTART_FAIL: "1"
    });
    expect(failedConfigure.code).not.toBe(0);
    expect(aiEnv()).toBe(beforeFailedEnv);
    expect(collectorEnv()).toBe(beforeFailedCollectorEnv);
    expect(fs.readFileSync(aiUnitPath, "utf8")).toBe(beforeFailedAiUnit);
    expect(fs.readFileSync(collectorUnitPath, "utf8")).toBe(beforeFailedCollectorUnit);
    expect(runtimeLines()).toEqual(beforeFailedRuntime);
    expect(serviceState("enabled")).toBe("enabled");
    expect(serviceState("active")).toBe("active");
    expect(failedConfigure.stderr + failedConfigure.stdout).toContain("rolling back");
    expect(fs.readFileSync(marker, "utf8")).toBe("persistent-history");
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.existsSync(localDir)).toBe(true);
  }, 30000);

  test("local Pi production provisioning uses a non-home path, rejects home traversal, migrates legacy disabled path, and documents exact steps", () => {
    const root = makeTemp("ai-usage-local-provision");
    const artifact = makeTemp("ai-usage-local-provision-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", "loc111").code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const aiDir = path.join(root, "ai-runtime");
    const stateDir = path.join(root, "ai-state");
    const localDir = path.join(root, "ai-local-safe");
    const env = admin.env(root, {
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: aiDir,
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: stateDir
    });
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        path.join(artifact, "opt"),
        "--release",
        "1.0.0-loc111",
        "--no-start",
      ],
      env
    );
    expect(install.code).toBe(0);
    const envPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "ai-usage-publisher.env");
    const aiUnitPath = path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-ai-usage-publisher.service");
    const defaultPath = "/var/lib/moto-dev-center-ai-usage-local";
    expect(fs.readFileSync(envPath, "utf8")).toContain(`MOTO_AI_USAGE_LOCAL_DIR=${defaultPath}`);
    expect(fs.readFileSync(aiUnitPath, "utf8")).toContain(`ReadOnlyPaths=-${defaultPath} -/run/moto-dev-center-workspace`);
    expect(fs.readFileSync(envPath, "utf8")).not.toContain("/home/");

    // Legacy home path is rejected explicitly rather than weakening /home or adding ACLs.
    const homePath = `/home/${humanUser}/.local/state/moto-dev-center/ai-usage`;
    const rejected = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-local", "--no-start"],
      { ...env, MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: homePath }
    );
    expect(rejected.code).not.toBe(0);
    expect(rejected.stderr).toContain("outside /home");
    expect(fs.readFileSync(envPath, "utf8")).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(fs.readFileSync(envPath, "utf8")).not.toContain(homePath);

    // Existing disabled legacy env migrates to the configured safe path on enable.
    fs.writeFileSync(
      envPath,
      fs.readFileSync(envPath, "utf8").replace(`MOTO_AI_USAGE_LOCAL_DIR=${defaultPath}`, `MOTO_AI_USAGE_LOCAL_DIR=${homePath}`)
    );
    fs.mkdirSync(localDir, { recursive: true });
    fs.chmodSync(localDir, 0o750);
    const migrated = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-local", "--no-start"],
      { ...env, MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: localDir }
    );
    expect(migrated.code).toBe(0);
    const migratedEnv = fs.readFileSync(envPath, "utf8");
    expect(migratedEnv).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=true");
    expect(migratedEnv).toContain(`MOTO_AI_USAGE_LOCAL_DIR=${localDir}`);
    expect(migratedEnv).not.toContain("/home/");
    expect(fs.readFileSync(aiUnitPath, "utf8")).toContain(`ReadOnlyPaths=-${localDir} -/run/moto-dev-center-workspace`);

    const doc = fs.readFileSync(path.join(REPO_ROOT, "docs/production-deployment.md"), "utf8");
    expect(doc).toContain(defaultPath);
    expect(doc).toContain("outside `/home`");
    expect(doc).toContain("namei -l /var/lib/moto-dev-center-ai-usage-local");
    expect(doc).toContain("install -d -m 0750 -o moto -g moto-dev-center-ai-usage-local");
    expect(doc).toContain("runuser -u moto-dev-center-ai-usage -- test -x /var/lib/moto-dev-center-ai-usage-local");
    expect(doc).toContain("--group-add");
    expect(doc).toContain("do not `chmod`/`setfacl` `/home` or `/home/moto`");
    expect(doc).toContain("MOTO_AI_USAGE_GROUP");
    expect(doc).not.toContain("(default `/home/<workspace-owner>/.local/state/moto-dev-center/ai-usage`)");
    const readme = fs.readFileSync(path.join(REPO_ROOT, "README.md"), "utf8");
    expect(readme).toContain(defaultPath);
    expect(readme).toContain("no `/home` permission or ACL changes");
    const architecture = fs.readFileSync(path.join(REPO_ROOT, "docs/architecture.md"), "utf8");
    expect(architecture).toContain("dedicated production path outside `/home`");
  }, 30000);
});

describe("AI usage configure runtime verification and transactional rollback", () => {
  const AI_UNIT = "moto-dev-center-ai-usage-publisher.service";
  const COLLECTOR_UNIT = "moto-dev-center-collector.service";
  const API_UNIT = "moto-dev-center-api.service";
  const WORKSPACE_UNIT = "moto-dev-center-workspace-publisher.service";
  const DOCKER_UNIT = "moto-dev-center-docker-publisher.service";

  function makeConfigureFixture(label: string) {
    const root = makeTemp(`${label}-root`);
    const artifact = makeTemp(`${label}-artifact`);
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", `${label}111`).code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const aiDir = path.join(root, "ai-runtime");
    const stateDir = path.join(root, "ai-state");
    const localDir = path.join(root, "ai-local");
    const credentialDir = path.join(root, "credentials");
    const credentialFile = path.join(credentialDir, "opencode-api-key");
    const codexBin = path.join(root, "codex-mock");
    fs.mkdirSync(credentialDir, { recursive: true });
    fs.chmodSync(credentialDir, 0o700);
    fs.writeFileSync(credentialFile, "synthetic-configure-secret-not-real\n");
    fs.chmodSync(credentialFile, 0o640);
    fs.writeFileSync(codexBin, "#!/bin/sh\nexit 0\n");
    fs.chmodSync(codexBin, 0o755);
    fs.mkdirSync(localDir, { recursive: true });
    fs.chmodSync(localDir, 0o750);
    fs.mkdirSync(stateDir, { recursive: true });
    fs.chmodSync(stateDir, 0o700);
    const marker = path.join(stateDir, "usage.sqlite3");
    fs.writeFileSync(marker, "persistent-state-marker");
    const env = admin.env(root, {
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: aiDir,
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: stateDir,
      MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: localDir,
      MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: credentialFile,
      MOTO_AI_USAGE_CODEX_BIN: codexBin,
      MOTO_DEPLOY_RUNTIME_VERIFY_INTERVAL_SECS: "0"
    });
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        path.join(artifact, "opt"),
        "--release",
        `1.0.0-${label}111`,
        "--no-start",
      ],
      env
    );
    expect(install.code, `${install.stdout}\n${install.stderr}`).toBe(0);
    const envPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "ai-usage-publisher.env");
    const collectorEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    const unitDir = env.MOTO_DEPLOY_SYSTEMD_DIR;
    const stateRoot = path.join(root, "systemctl-state");
    const seedService = (unit: string, enabled: boolean, active: boolean) => {
      fs.mkdirSync(stateRoot, { recursive: true });
      fs.writeFileSync(path.join(stateRoot, `${unit}.enabled`), `${enabled ? "enabled" : "disabled"}\n`);
      fs.writeFileSync(path.join(stateRoot, `${unit}.active`), `${active ? "active" : "inactive"}\n`);
    };
    const serviceState = (unit: string, kind: "enabled" | "active") => {
      const file = path.join(stateRoot, `${unit}.${kind}`);
      return fs.existsSync(file)
        ? fs.readFileSync(file, "utf8").trim()
        : kind === "enabled"
          ? "disabled"
          : "inactive";
    };
    const aiEnv = () => fs.readFileSync(envPath, "utf8");
    const savedLines = (content: string) =>
      content
        .split("\n")
        .filter((line) => line.startsWith("MOTO_AI_USAGE_"))
        .sort();
    const rawEnviron = (pid = 7001) => fs.readFileSync(path.join(root, "proc", String(pid), "environ"));
    const runtimeLines = (pid = 7001) =>
      rawEnviron(pid)
        .toString("utf8")
        .split("\0")
        .filter((line) => line.length > 0 && line.startsWith("MOTO_AI_USAGE_"))
        .sort();
    const configure = (args: string[], extra: Record<string, string> = {}) =>
      runScript("deploy-production.sh", ["configure", ...args], { ...env, ...extra });
    const logDelta = (from: string) => fakeLog(root).slice(from.length);
    return {
      root,
      env,
      envPath,
      collectorEnvPath,
      unitDir,
      stateRoot,
      credentialFile,
      localDir,
      marker,
      seedService,
      serviceState,
      aiEnv,
      savedLines,
      rawEnviron,
      runtimeLines,
      configure,
      logDelta
    };
  }

  test("parses NUL-delimited process environments, handles startup races/PID changes, rejects mismatches, and distinguishes empty data", () => {
    const fx = makeConfigureFixture("runtime-verify");

    expect(fx.configure(["--enable-ai-usage-opencode"]).code).toBe(0);
    const raw = fx.rawEnviron(7001);
    expect(raw.includes(0)).toBe(true);
    expect(raw.toString("utf8")).not.toContain("\nMOTO_AI_USAGE_");
    expect(fs.readFileSync(path.join(fx.root, "proc", "7001", "cgroup"), "utf8")).toContain(
      "moto-dev-center-ai-usage-publisher.service"
    );
    expect(fx.runtimeLines()).toEqual(fx.savedLines(fx.aiEnv()));

    // Successful local enable while both provider integrations are already active.
    expect(fx.configure(["--enable-ai-usage-chatgpt"]).code).toBe(0);
    const enableLocal = fx.configure(["--enable-ai-usage-local"]);
    expect(enableLocal.code).toBe(0);
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=true");
    expect(fx.runtimeLines()).toEqual(fx.savedLines(fx.aiEnv()));

    // Existing idempotent behavior remains: no service mutations.
    const beforeIdempotentLog = fakeLog(fx.root);
    const idempotent = fx.configure(["--enable-ai-usage-local"]);
    expect(idempotent.code).toBe(0);
    expect(idempotent.stdout).toContain("configuration unchanged");
    const idempotentDelta = fx.logDelta(beforeIdempotentLog);
    expect(idempotentDelta).not.toContain("systemctl restart");
    expect(idempotentDelta).not.toContain("systemctl daemon-reload");

    // Temporarily empty procfs during startup must retry and then confirm the environment.
    const beforeEmptyLog = fakeLog(fx.root);
    const emptyRetry = fx.configure(["--disable-ai-usage-local"], {
      FAKE_AI_USAGE_STARTUP_EMPTY_SHOWS: "3",
      MOTO_DEPLOY_RUNTIME_VERIFY_ATTEMPTS: "12"
    });
    expect(emptyRetry.code).toBe(0);
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expect(fx.runtimeLines()).toEqual(fx.savedLines(fx.aiEnv()));
    expect(fx.logDelta(beforeEmptyLog)).toContain("systemctl show -p MainPID --value moto-dev-center-ai-usage-publisher.service");

    // MainPID changing after restart must re-resolve to the live associated process.
    const beforePidLog = fakeLog(fx.root);
    const pidChange = fx.configure(["--enable-ai-usage-local"], {
      FAKE_AI_USAGE_PID_SEQUENCE: "7001,7002",
      MOTO_DEPLOY_RUNTIME_VERIFY_ATTEMPTS: "8"
    });
    expect(pidChange.code).toBe(0);
    expect(fx.runtimeLines(7002)).toEqual(fx.savedLines(fx.aiEnv()));
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=true");
    expect(fx.logDelta(beforePidLog)).toContain("systemctl show -p MainPID --value moto-dev-center-ai-usage-publisher.service");
    fs.rmSync(path.join(fx.stateRoot, "ai-pid-seq-index"), { force: true });

    // Actual runtime value mismatch fails closed and reports only key names, then rolls back.
    const beforeMismatchEnv = fx.aiEnv();
    const mismatch = fx.configure(["--disable-ai-usage-local"], {
      FAKE_AI_USAGE_ENV_MISMATCH_KEY: "MOTO_AI_USAGE_LOCAL_ENABLED",
      FAKE_AI_USAGE_ENV_MISMATCH_VALUE: "true",
      MOTO_DEPLOY_RUNTIME_VERIFY_ATTEMPTS: "3"
    });
    expect(mismatch.code).not.toBe(0);
    expect(mismatch.stderr).toContain("saved and effective runtime AI usage configuration disagree for key(s)");
    expect(mismatch.stderr).toContain("MOTO_AI_USAGE_LOCAL_ENABLED");
    expect(`${mismatch.stdout}\n${mismatch.stderr}`).not.toContain("synthetic-configure-secret-not-real");
    expect(fx.aiEnv()).toBe(beforeMismatchEnv);
    expect(fx.runtimeLines()).toEqual(fx.savedLines(fx.aiEnv()));

    // Permanently empty process environment reports empty data distinctly from a mismatch.
    const emptyFailure = fx.configure(["--disable-ai-usage-local"], {
      FAKE_AI_USAGE_STARTUP_EMPTY_SHOWS: "99",
      MOTO_DEPLOY_RUNTIME_VERIFY_ATTEMPTS: "2"
    });
    expect(emptyFailure.code).not.toBe(0);
    expect(emptyFailure.stderr).toContain("runtime environment is empty after activation");
    expect(emptyFailure.stderr).not.toContain("configuration disagree");

    // Missing/unreadable runtime environment is reported distinctly and fails closed.
    const missingFailure = fx.configure(["--disable-ai-usage-local"], {
      FAKE_AI_USAGE_ENV_MISSING: "1",
      MOTO_DEPLOY_RUNTIME_VERIFY_ATTEMPTS: "2"
    });
    expect(missingFailure.code).not.toBe(0);
    expect(missingFailure.stderr).toContain("runtime environment is unreadable after activation");
    expect(missingFailure.stderr).not.toContain("configuration disagree");
    expect(fs.existsSync(fx.marker)).toBe(true);
    expect(fs.existsSync(fx.credentialFile)).toBe(true);
  }, 60000);

  test("failed AI configuration preserves unrelated enabled/active services, restores previous state, and reports rollback failures", () => {
    const fx = makeConfigureFixture("transaction-rollback");
    fx.seedService(API_UNIT, true, true);
    fx.seedService(COLLECTOR_UNIT, true, true);
    fx.seedService(WORKSPACE_UNIT, true, true);
    fx.seedService(DOCKER_UNIT, true, true);
    const dockerEnvPath = path.join(fx.env.MOTO_DEPLOY_ETC_DIR, "docker-publisher.env");
    const dockerEnvBefore = fs.readFileSync(dockerEnvPath, "utf8");
    const dockerUnitPath = path.join(fx.unitDir, "moto-dev-center-docker-publisher.service");
    const dockerUnitBefore = fs.readFileSync(dockerUnitPath, "utf8");
    const workspaceEnvPath = path.join(fx.env.MOTO_DEPLOY_ETC_DIR, "publisher.env");
    const workspaceEnvBefore = fs.readFileSync(workspaceEnvPath, "utf8");
    const apiEnvPath = path.join(fx.env.MOTO_DEPLOY_ETC_DIR, "api.env");
    const apiEnvBefore = fs.readFileSync(apiEnvPath, "utf8");
    const currentBefore = fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"));
    const releasesBefore = fs.readdirSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "releases")).sort();

    expect(fx.configure(["--enable-ai-usage-opencode"]).code).toBe(0);
    expect(fx.configure(["--enable-ai-usage-chatgpt"]).code).toBe(0);
    expect(fx.serviceState(DOCKER_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(DOCKER_UNIT, "active")).toBe("active");
    expect(fx.serviceState(WORKSPACE_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(WORKSPACE_UNIT, "active")).toBe("active");
    expect(fx.serviceState(API_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(API_UNIT, "active")).toBe("active");
    expect(fx.serviceState(COLLECTOR_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(COLLECTOR_UNIT, "active")).toBe("active");
    expect(fx.serviceState(AI_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(AI_UNIT, "active")).toBe("active");

    const beforeFailureEnv = fx.aiEnv();
    const beforeFailureLog = fakeLog(fx.root);
    const failedLocal = fx.configure(["--enable-ai-usage-local"], {
      FAKE_AI_USAGE_ENV_MISMATCH_KEY: "MOTO_AI_USAGE_LOCAL_ENABLED",
      FAKE_AI_USAGE_ENV_MISMATCH_VALUE: "false",
      MOTO_DEPLOY_RUNTIME_VERIFY_ATTEMPTS: "2"
    });
    expect(failedLocal.code).not.toBe(0);
    const failureDelta = fx.logDelta(beforeFailureLog);
    // No unrelated service may be disabled, stopped, started, restarted, or targeted by rollback mutations.
    for (const unit of [DOCKER_UNIT, WORKSPACE_UNIT, API_UNIT, COLLECTOR_UNIT]) {
      expect(failureDelta).not.toMatch(new RegExp(`systemctl (enable|disable|stop|start|restart) ${unit}`));
    }
    expect(failureDelta).toContain(AI_UNIT);
    expect(fx.aiEnv()).toBe(beforeFailureEnv);
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_OPENCODE_ENABLED=true");
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_CODEX_ENABLED=true");
    expect(fx.aiEnv()).toContain("MOTO_AI_USAGE_LOCAL_ENABLED=false");
    expect(fx.runtimeLines()).toEqual(fx.savedLines(fx.aiEnv()));
    expect(fx.serviceState(DOCKER_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(DOCKER_UNIT, "active")).toBe("active");
    expect(fx.serviceState(WORKSPACE_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(WORKSPACE_UNIT, "active")).toBe("active");
    expect(fx.serviceState(API_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(API_UNIT, "active")).toBe("active");
    expect(fx.serviceState(COLLECTOR_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(COLLECTOR_UNIT, "active")).toBe("active");
    expect(fx.serviceState(AI_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(AI_UNIT, "active")).toBe("active");
    expect(fs.readFileSync(dockerEnvPath, "utf8")).toBe(dockerEnvBefore);
    expect(fs.readFileSync(dockerUnitPath, "utf8")).toBe(dockerUnitBefore);
    expect(fs.readFileSync(workspaceEnvPath, "utf8")).toBe(workspaceEnvBefore);
    expect(fs.readFileSync(apiEnvPath, "utf8")).toBe(apiEnvBefore);
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(currentBefore);
    expect(fs.readdirSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "releases")).sort()).toEqual(releasesBefore);
    expect(fs.existsSync(fx.marker)).toBe(true);
    expect(fs.existsSync(fx.credentialFile)).toBe(true);
    expect(fs.existsSync(fx.localDir)).toBe(true);

    // Rollback failure must be reported explicitly while unrelated services remain untouched.
    const beforeRollbackFailureLog = fakeLog(fx.root);
    const rollbackFailure = fx.configure(["--enable-ai-usage-local"], {
      FAKE_SYSTEMCTL_RESTART_FAIL: "1",
      FAKE_SYSTEMCTL_START_FAIL: "1"
    });
    expect(rollbackFailure.code).not.toBe(0);
    expect(rollbackFailure.stderr).toContain("rollback failed");
    expect(rollbackFailure.stderr).toContain(AI_UNIT);
    const rollbackDelta = fx.logDelta(beforeRollbackFailureLog);
    for (const unit of [DOCKER_UNIT, WORKSPACE_UNIT, API_UNIT, COLLECTOR_UNIT]) {
      expect(rollbackDelta).not.toMatch(new RegExp(`systemctl (enable|disable|stop|start|restart) ${unit}`));
    }
    expect(fx.aiEnv()).toBe(beforeFailureEnv);
    expect(fx.serviceState(DOCKER_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(DOCKER_UNIT, "active")).toBe("active");
    expect(fx.serviceState(WORKSPACE_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(WORKSPACE_UNIT, "active")).toBe("active");
    expect(fx.serviceState(API_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(API_UNIT, "active")).toBe("active");
    expect(fx.serviceState(COLLECTOR_UNIT, "enabled")).toBe("enabled");
    expect(fx.serviceState(COLLECTOR_UNIT, "active")).toBe("active");
    expect(fs.readFileSync(dockerEnvPath, "utf8")).toBe(dockerEnvBefore);
    expect(fs.readFileSync(dockerUnitPath, "utf8")).toBe(dockerUnitBefore);
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(currentBefore);
    expect(fs.readdirSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "releases")).sort()).toEqual(releasesBefore);
    expect(fs.existsSync(fx.marker)).toBe(true);
    expect(fs.existsSync(fx.credentialFile)).toBe(true);
  }, 60000);
});


describe("task management deployment disabled default, activation, and preservation", () => {
  test("defaults disabled, refuses unsafe activation, enables transactionally, disables, and preserves data across lifecycle", () => {
    const root = makeTemp("tasks-deploy");
    const artifact = makeTemp("tasks-deploy-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    const artifactEnv = testEnv(artifact);
    expect(packageRelease(artifact, "1.0.0", "tsk111").code).toBe(0);
    makeStaticDir(root);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const taskStateDir = path.join(root, "var-lib-tasks");
    const env = admin.env(root, {
      MOTO_SERVICE_USER_API: humanUser,
      MOTO_DEPLOY_TASKS_STATE_DIR: taskStateDir,
    });
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        artifactEnv.MOTO_DEPLOY_ROOT,
        "--release",
        "1.0.0-tsk111",
        "--no-start",
      ],
      env
    );
    expect(install.code, `${install.stdout}\n${install.stderr}`).toBe(0);
    const apiEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env");
    const apiUnitPath = path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-api.service");
    const collectorEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env");
    const publisherEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "publisher.env");
    const apiEnv = () => fs.readFileSync(apiEnvPath, "utf8");
    const apiUnit = () => fs.readFileSync(apiUnitPath, "utf8");
    const disabledEnv = apiEnv();
    expect(disabledEnv).toContain("MOTO_TASKS_ENABLED=false");
    expect(disabledEnv).toContain("MOTO_TASKS_STATE_DIR=\n");
    expect(disabledEnv).toContain("MOTO_TASKS_TRUSTED_ORIGIN=\n");
    expect(apiUnit()).not.toContain("StateDirectory=moto-dev-center-tasks");
    expect(apiUnit()).not.toContain("StateDirectoryMode=0700");
    expect(fs.existsSync(taskStateDir)).toBe(false);
    const statusDisabled = runScript("deploy-production.sh", ["status"], env);
    expect(statusDisabled.code).toBe(0);
    expect(statusDisabled.stdout).toContain("tasks_enabled=false");
    expect(statusDisabled.stdout).toContain("tasks_trusted_origin_configured=false");
    const validateDisabled = runScript("deploy-production.sh", ["validate"], env);
    expect(validateDisabled.code).toBe(0);

    const logBefore = fakeLog(root);
    const refusalCases: Array<[string[], string]> = [
      [["configure", "--enable-tasks", "--no-start"], "--tasks-trusted-origin"],
      [
        ["configure", "--enable-tasks", "--tasks-trusted-origin", "https://tasks.tailnet.ts.net", "--no-start"],
        "--accept-single-operator-tailnet-trust",
      ],
      [
        [
          "configure",
          "--enable-tasks",
          "--tasks-trusted-origin",
          "http://tasks.tailnet.ts.net",
          "--accept-single-operator-tailnet-trust",
          "--no-start",
        ],
        "canonical HTTPS origin",
      ],
      [
        [
          "configure",
          "--enable-tasks",
          "--tasks-trusted-origin",
          "https://*.tailnet.ts.net",
          "--accept-single-operator-tailnet-trust",
          "--no-start",
        ],
        "canonical HTTPS origin",
      ],
      [
        [
          "configure",
          "--enable-tasks",
          "--tasks-trusted-origin",
          "https://a.tailnet.ts.net,https://b.tailnet.ts.net",
          "--accept-single-operator-tailnet-trust",
          "--no-start",
        ],
        "canonical HTTPS origin",
      ],
      [
        [
          "configure",
          "--enable-tasks",
          "--tasks-trusted-origin",
          "https://tasks.tailnet.ts.net/path",
          "--accept-single-operator-tailnet-trust",
          "--no-start",
        ],
        "canonical HTTPS origin",
      ],
      [
        [
          "configure",
          "--enable-tasks",
          "--tasks-trusted-origin",
          "https://tasks.tailnet.ts.net",
          "--accept-single-operator-tailnet-trust",
          "--enable-ai-usage-opencode",
          "--no-start",
        ],
        "cannot combine task configuration",
      ],
    ];
    for (const [args, message] of refusalCases) {
      const result = runScript("deploy-production.sh", args, env);
      expect(result.code, args.join(" ")).not.toBe(0);
      expect(`${result.stdout}\n${result.stderr}`, args.join(" ")).toContain(message);
    }
    expect(apiEnv()).toBe(disabledEnv);
    expect(apiUnit()).not.toContain("StateDirectory=moto-dev-center-tasks");
    expect(fs.existsSync(taskStateDir)).toBe(false);
    expect(fakeLog(root)).toBe(logBefore);

    const enable = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--enable-tasks",
        "--tasks-trusted-origin",
        "https://tasks.tailnet.ts.net",
        "--accept-single-operator-tailnet-trust",
        "--no-start",
      ],
      env
    );
    expect(enable.code, `${enable.stdout}\n${enable.stderr}`).toBe(0);
    expect(enable.stdout).toContain("CSRF protection is not authentication");
    expect(apiEnv()).toContain("MOTO_TASKS_ENABLED=true");
    expect(apiEnv()).toContain(`MOTO_TASKS_STATE_DIR=${taskStateDir}`);
    expect(apiEnv()).toContain("MOTO_TASKS_TRUSTED_ORIGIN=https://tasks.tailnet.ts.net");
    expect(apiUnit()).toContain("StateDirectory=moto-dev-center-tasks");
    expect(apiUnit()).toContain("StateDirectoryMode=0700");
    expect(apiUnit()).toContain("ProtectHome=yes");
    expect(apiUnit()).toContain("ProtectSystem=strict");
    expect(fs.existsSync(taskStateDir)).toBe(true);
    expect(fs.statSync(taskStateDir).mode & 0o777).toBe(0o700);
    expect(fs.statSync(taskStateDir).uid).toBe(process.getuid?.() ?? 0);
    const marker = createSqliteFixture(path.join(taskStateDir, "tasks.sqlite3"), 1);
    fs.chmodSync(marker, 0o600);
    const markerBytes = fs.readFileSync(marker);
    for (const name of [
      "moto-dev-center-collector.service",
      "moto-dev-center-workspace-publisher.service",
      "moto-dev-center-docker-publisher.service",
      "moto-dev-center-ai-usage-publisher.service",
    ]) {
      const unit = fs.readFileSync(path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, name), "utf8");
      expect(unit, name).not.toContain("StateDirectory=moto-dev-center-tasks");
      expect(unit, name).not.toContain(taskStateDir);
    }
    expect(fs.readFileSync(collectorEnvPath, "utf8")).not.toContain("MOTO_TASKS_");
    expect(fs.readFileSync(publisherEnvPath, "utf8")).not.toContain("MOTO_TASKS_");
    const statusEnabled = runScript("deploy-production.sh", ["status"], env);
    expect(statusEnabled.stdout).toContain("tasks_enabled=true");
    expect(statusEnabled.stdout).toContain("tasks_trusted_origin_configured=true");
    expect(statusEnabled.stdout).toContain("tasks_state_dir_mode=700");
    expect(runScript("deploy-production.sh", ["validate"], env).code).toBe(0);

    const disable = runScript(
      "deploy-production.sh",
      ["configure", "--disable-tasks", "--no-start"],
      env
    );
    expect(disable.code, `${disable.stdout}\n${disable.stderr}`).toBe(0);
    expect(disable.stdout).toContain("task data and state directory preserved");
    expect(apiEnv()).toContain("MOTO_TASKS_ENABLED=false");
    expect(apiEnv()).toContain("MOTO_TASKS_STATE_DIR=\n");
    expect(apiEnv()).toContain("MOTO_TASKS_TRUSTED_ORIGIN=\n");
    expect(apiUnit()).not.toContain("StateDirectory=moto-dev-center-tasks");
    expect(fs.readFileSync(marker)).toEqual(markerBytes);
    expect(runScript("deploy-production.sh", ["validate"], env).code).toBe(0);

    // Re-enable, upgrade, failed upgrade, and rollback preserve configuration/data.
    expect(
      runScript(
        "deploy-production.sh",
        [
          "configure",
          "--enable-tasks",
          "--tasks-trusted-origin",
          "https://tasks.tailnet.ts.net",
          "--accept-single-operator-tailnet-trust",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    expect(packageRelease(root, "2.0.0", "tsk222", false).code).toBe(0);
    const upgrade = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "2.0.0-tsk222", "--no-start"],
      env
    );
    expect(upgrade.code, `${upgrade.stdout}\n${upgrade.stderr}`).toBe(0);
    expect(apiEnv()).toContain("MOTO_TASKS_ENABLED=true");
    expect(apiEnv()).toContain("MOTO_TASKS_TRUSTED_ORIGIN=https://tasks.tailnet.ts.net");
    expect(apiUnit()).toContain("StateDirectory=moto-dev-center-tasks");
    expect(fs.readFileSync(marker)).toEqual(markerBytes);
    const currentBeforeFailed = fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"));
    expect(packageRelease(root, "3.0.0", "tsk333", false).code).toBe(0);
    const failedUpgrade = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "3.0.0-tsk333", "--no-start"],
      { ...env, FAKE_SYSTEMD_ANALYZE_FAIL: "1" }
    );
    expect(failedUpgrade.code).not.toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(currentBeforeFailed);
    expect(apiEnv()).toContain("MOTO_TASKS_ENABLED=true");
    expect(fs.readFileSync(marker)).toEqual(markerBytes);
    const rollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.0.0-tsk111", "--no-start"],
      env
    );
    expect(rollback.code, `${rollback.stdout}\n${rollback.stderr}`).toBe(0);
    expect(rollback.stdout).toContain("task configuration and task state directory preserved");
    expect(fs.readFileSync(marker)).toEqual(markerBytes);
    const uninstall = runScript("deploy-production.sh", ["uninstall"], env);
    expect(uninstall.code).toBe(0);
    expect(fs.existsSync(marker)).toBe(true);
    expect(fs.existsSync(apiUnitPath)).toBe(false);
  }, 20000);

  test("upgrade keeps tasks disabled and migrates legacy api.env task defaults without implicit activation", () => {
    const root = makeTemp("tasks-disabled-upgrade");
    const artifact = makeTemp("tasks-disabled-upgrade-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    makeStaticDir(root);
    const artifactEnv = testEnv(artifact);
    expect(packageRelease(artifact, "1.0.0", "tsd111").code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const taskStateDir = path.join(root, "var-lib-tasks-disabled");
    const env = admin.env(root, {
      MOTO_SERVICE_USER_API: humanUser,
      MOTO_DEPLOY_TASKS_STATE_DIR: taskStateDir,
    });
    expect(
      runScript(
        "deploy-production.sh",
        [
          "install",
          "--source-root",
          artifactEnv.MOTO_DEPLOY_ROOT,
          "--release",
          "1.0.0-tsd111",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    const apiEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env");
    const legacyEnv = fs
      .readFileSync(apiEnvPath, "utf8")
      .split("\n")
      .filter((line) => !line.startsWith("MOTO_TASKS_"))
      .join("\n");
    fs.writeFileSync(apiEnvPath, legacyEnv);
    expect(packageRelease(root, "2.0.0", "tsd222", false).code).toBe(0);
    const upgrade = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "2.0.0-tsd222", "--no-start"],
      env
    );
    expect(upgrade.code, `${upgrade.stdout}\n${upgrade.stderr}`).toBe(0);
    const migrated = fs.readFileSync(apiEnvPath, "utf8");
    expect(migrated).toContain("MOTO_TASKS_ENABLED=false");
    expect(migrated).toContain("MOTO_TASKS_STATE_DIR=\n");
    expect(migrated).toContain("MOTO_TASKS_TRUSTED_ORIGIN=\n");
    const apiUnit = fs.readFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-api.service"),
      "utf8"
    );
    expect(apiUnit).not.toContain("StateDirectory=moto-dev-center-tasks");
    expect(fs.existsSync(taskStateDir)).toBe(false);
  });

  test("validation rejects unsafe enabled task state/origin and rollback failure preserves API config", () => {
    const root = makeTemp("tasks-deploy-validation");
    const artifact = makeTemp("tasks-deploy-validation-artifact");
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    const artifactEnv = testEnv(artifact);
    expect(packageRelease(artifact, "1.0.0", "tsv111").code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const taskStateDir = path.join(root, "tasks-state-unsafe");
    const env = admin.env(root, {
      MOTO_SERVICE_USER_API: humanUser,
      MOTO_DEPLOY_TASKS_STATE_DIR: taskStateDir,
    });
    expect(
      runScript(
        "deploy-production.sh",
        [
          "install",
          "--source-root",
          artifactEnv.MOTO_DEPLOY_ROOT,
          "--release",
          "1.0.0-tsv111",
          "--no-start",
        ],
        env
      ).code
    ).toBe(0);
    const apiEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env");
    const apiUnitPath = path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-api.service");
    const originalEnv = fs.readFileSync(apiEnvPath, "utf8");
    const originalUnit = fs.readFileSync(apiUnitPath, "utf8");
    // Symlinked task state directory is refused before mutation.
    const outside = path.join(root, "outside-tasks");
    fs.mkdirSync(outside, { recursive: true });
    fs.chmodSync(outside, 0o700);
    fs.symlinkSync(outside, taskStateDir);
    const symlinkEnable = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--enable-tasks",
        "--tasks-trusted-origin",
        "https://tasks.tailnet.ts.net",
        "--accept-single-operator-tailnet-trust",
        "--no-start",
      ],
      env
    );
    expect(symlinkEnable.code).not.toBe(0);
    expect(symlinkEnable.stderr).toContain("symlink");
    expect(fs.readFileSync(apiEnvPath, "utf8")).toBe(originalEnv);
    expect(fs.readFileSync(apiUnitPath, "utf8")).toBe(originalUnit);
    fs.unlinkSync(taskStateDir);

    // Restart failure during activation rolls back API env/unit and removes empty created dir.
    const failedRestart = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--enable-tasks",
        "--tasks-trusted-origin",
        "https://tasks.tailnet.ts.net",
        "--accept-single-operator-tailnet-trust",
      ],
      { ...env, FAKE_SYSTEMCTL_RESTART_FAIL: "1" }
    );
    expect(failedRestart.code).not.toBe(0);
    expect(failedRestart.stderr).toContain("rolled back API environment/unit/service changes");
    expect(fs.readFileSync(apiEnvPath, "utf8")).toBe(originalEnv);
    expect(fs.readFileSync(apiUnitPath, "utf8")).toBe(originalUnit);
    expect(fs.existsSync(taskStateDir)).toBe(false);

    // Validation rejects disabled config carrying stale path/origin and enabled invalid origin.
    const staleDisabled = originalEnv
      .replace("MOTO_TASKS_STATE_DIR=\n", `MOTO_TASKS_STATE_DIR=${taskStateDir}\n`)
      .replace("MOTO_TASKS_TRUSTED_ORIGIN=\n", "MOTO_TASKS_TRUSTED_ORIGIN=https://tasks.tailnet.ts.net\n");
    fs.writeFileSync(apiEnvPath, staleDisabled);
    const rejectedDisabled = runScript("deploy-production.sh", ["validate"], env);
    expect(rejectedDisabled.code).not.toBe(0);
    expect(rejectedDisabled.stderr).toContain("disabled task management requires blank MOTO_TASKS_STATE_DIR");
    fs.writeFileSync(apiEnvPath, originalEnv);
  });
});

describe("transactional rollback hardening and schema compatibility", () => {
  const API_UNIT = "moto-dev-center-api.service";
  const COLLECTOR_UNIT = "moto-dev-center-collector.service";
  const WORKSPACE_UNIT = "moto-dev-center-workspace-publisher.service";
  const DOCKER_UNIT = "moto-dev-center-docker-publisher.service";
  const AI_UNIT = "moto-dev-center-ai-usage-publisher.service";
  const UNRELATED_UNIT = "unrelated-test.service";
  const ALL_SERVICE_UNITS = [
    API_UNIT,
    COLLECTOR_UNIT,
    WORKSPACE_UNIT,
    DOCKER_UNIT,
    AI_UNIT,
    UNRELATED_UNIT,
  ];

  function makeRollbackFixture(label: string) {
    const root = makeTemp(`harden-${label}-root`);
    const artifact = makeTemp(`harden-${label}-artifact`);
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", "hdl111").code).toBe(0);
    expect(packageRelease(artifact, "2.0.0", "hdu222").code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const taskStateDir = path.join(root, "var-lib-tasks");
    const aiDir = path.join(root, "ai-runtime");
    const aiStateDir = path.join(root, "ai-state");
    const aiLocalDir = path.join(root, "ai-local");
    const credentialDir = path.join(root, "credentials");
    const credentialFile = path.join(credentialDir, "opencode-api-key");
    fs.mkdirSync(credentialDir, { recursive: true });
    fs.chmodSync(credentialDir, 0o700);
    fs.writeFileSync(credentialFile, "synthetic-harden-secret-not-real\n");
    fs.chmodSync(credentialFile, 0o640);
    fs.mkdirSync(aiStateDir, { recursive: true });
    fs.chmodSync(aiStateDir, 0o700);
    fs.mkdirSync(aiLocalDir, { recursive: true });
    fs.chmodSync(aiLocalDir, 0o750);
    const env = admin.env(root, {
      MOTO_SERVICE_USER_API: humanUser,
      MOTO_DEPLOY_TASKS_STATE_DIR: taskStateDir,
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: aiDir,
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: aiStateDir,
      MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: aiLocalDir,
      MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: credentialFile,
      MOTO_DEPLOY_ROLLBACK_HEALTH_ATTEMPTS: "1",
      MOTO_DEPLOY_ROLLBACK_HEALTH_INTERVAL_SECS: "0",
      MOTO_DEPLOY_ROLLBACK_HEALTH_TIMEOUT_SECS: "1",
    });
    const install = runScript(
      "deploy-production.sh",
      [
        "install",
        "--source-root",
        path.join(artifact, "opt"),
        "--release",
        "2.0.0-hdu222",
        "--no-start",
      ],
      env
    );
    expect(install.code, `${install.stdout}\n${install.stderr}`).toBe(0);
    const enableTasks = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--enable-tasks",
        "--tasks-trusted-origin",
        "https://tasks.tailnet.ts.net",
        "--accept-single-operator-tailnet-trust",
        "--no-start",
      ],
      env
    );
    expect(enableTasks.code, `${enableTasks.stdout}\n${enableTasks.stderr}`).toBe(0);
    const enableAi = runScript(
      "deploy-production.sh",
      [
        "configure",
        "--enable-ai-usage-opencode",
        "--enable-ai-usage-local",
        "--ai-usage-credential-file",
        credentialFile,
        "--no-start",
      ],
      env
    );
    expect(enableAi.code, `${enableAi.stdout}\n${enableAi.stderr}`).toBe(0);

    const taskDb = createSqliteFixture(path.join(taskStateDir, "tasks.sqlite3"), 1);
    fs.chmodSync(taskDb, 0o600);
    const aiDb = createSqliteFixture(path.join(aiStateDir, "usage.sqlite3"), 1);
    fs.chmodSync(aiDb, 0o600);
    fs.mkdirSync(path.join(aiLocalDir, "nested"), { recursive: true });
    const localMarker = path.join(aiLocalDir, "usage-input.json");
    fs.writeFileSync(localMarker, '{"schema_version":1}\n');
    fs.chmodSync(localMarker, 0o640);

    const legacyDir = path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-hdl111");
    fs.cpSync(
      path.join(artifact, "opt", "releases", "1.0.0-hdl111"),
      legacyDir,
      { recursive: true }
    );
    fs.rmSync(path.join(legacyDir, "bin", "moto-workspace-publisher"));
    fs.rmSync(path.join(legacyDir, "bin", "moto-ai-usage-publisher"));
    const legacySums = fs
      .readFileSync(path.join(legacyDir, "SHA256SUMS"), "utf8")
      .split("\n")
      .filter(
        (line) =>
          !line.includes("moto-workspace-publisher") &&
          !line.includes("moto-ai-usage-publisher")
      )
      .join("\n");
    fs.writeFileSync(path.join(legacyDir, "SHA256SUMS"), legacySums);

    const stateRoot = path.join(root, "systemctl-state");
    const seedService = (unit: string, enabled: boolean, active: boolean) => {
      fs.mkdirSync(stateRoot, { recursive: true });
      fs.writeFileSync(
        path.join(stateRoot, `${unit}.enabled`),
        `${enabled ? "enabled" : "disabled"}\n`
      );
      fs.writeFileSync(
        path.join(stateRoot, `${unit}.active`),
        `${active ? "active" : "inactive"}\n`
      );
    };
    const serviceState = (unit: string, kind: "enabled" | "active") => {
      const file = path.join(stateRoot, `${unit}.${kind}`);
      if (!fs.existsSync(file)) return kind === "enabled" ? "disabled" : "inactive";
      return fs.readFileSync(file, "utf8").trim();
    };
    seedService(API_UNIT, true, true);
    seedService(COLLECTOR_UNIT, true, true);
    seedService(WORKSPACE_UNIT, true, true);
    seedService(DOCKER_UNIT, false, false);
    seedService(AI_UNIT, true, true);
    seedService(UNRELATED_UNIT, true, true);

    const envDir = env.MOTO_DEPLOY_ETC_DIR;
    const unitDir = env.MOTO_DEPLOY_SYSTEMD_DIR;
    const envNames = [
      "api.env",
      "collector.env",
      "publisher.env",
      "docker-publisher.env",
      "ai-usage-publisher.env",
    ];
    const unitNames = [
      API_UNIT,
      COLLECTOR_UNIT,
      WORKSPACE_UNIT,
      DOCKER_UNIT,
      AI_UNIT,
    ];
    const snapshotEnv = Object.fromEntries(
      envNames.map((name) => [name, fs.readFileSync(path.join(envDir, name), "utf8")])
    );
    const snapshotUnits = Object.fromEntries(
      unitNames.map((name) => [name, fs.readFileSync(path.join(unitDir, name), "utf8")])
    );
    const snapshotServices = Object.fromEntries(
      ALL_SERVICE_UNITS.map((unit) => [
        unit,
        {
          enabled: serviceState(unit, "enabled"),
          active: serviceState(unit, "active"),
        },
      ])
    );
    const snapshot = {
      env: snapshotEnv,
      units: snapshotUnits,
      services: snapshotServices,
      current: fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current")),
      releases: fs.readdirSync(path.join(env.MOTO_DEPLOY_ROOT, "releases")).sort(),
      taskBytes: fs.readFileSync(taskDb),
      aiBytes: fs.readFileSync(aiDb),
      credentialBytes: fs.readFileSync(credentialFile),
      localMarkerBytes: fs.readFileSync(localMarker),
    };
    const rollback = (extra: Record<string, string> = {}) =>
      runScript(
        "deploy-production.sh",
        ["rollback", "--release", "1.0.0-hdl111"],
        { ...env, ...extra }
      );
    const expectPersistentStatePreserved = () => {
      expect(fs.readFileSync(taskDb)).toEqual(snapshot.taskBytes);
      expect(fs.readFileSync(aiDb)).toEqual(snapshot.aiBytes);
      expect(fs.readFileSync(credentialFile)).toEqual(snapshot.credentialBytes);
      expect(fs.readFileSync(localMarker)).toEqual(snapshot.localMarkerBytes);
      expect(fs.statSync(taskDb).mode & 0o777).toBe(0o600);
      expect(fs.statSync(aiDb).mode & 0o777).toBe(0o600);
      expect(fs.statSync(credentialFile).mode & 0o777).toBe(0o640);
      expect(fs.existsSync(taskDb + "-wal")).toBe(false);
      expect(fs.existsSync(taskDb + "-shm")).toBe(false);
      expect(fs.existsSync(aiDb + "-wal")).toBe(false);
      expect(fs.existsSync(aiDb + "-shm")).toBe(false);
    };
    const expectDeploymentRestored = () => {
      expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(snapshot.current);
      expect(fs.readdirSync(path.join(env.MOTO_DEPLOY_ROOT, "releases")).sort()).toEqual(
        snapshot.releases
      );
      for (const name of envNames) {
        expect(fs.readFileSync(path.join(envDir, name), "utf8"), name).toBe(snapshot.env[name]);
      }
      for (const name of unitNames) {
        expect(fs.readFileSync(path.join(unitDir, name), "utf8"), name).toBe(
          snapshot.units[name]
        );
      }
      for (const unit of ALL_SERVICE_UNITS) {
        expect(serviceState(unit, "enabled"), `${unit} enabled`).toBe(
          snapshot.services[unit].enabled
        );
        expect(serviceState(unit, "active"), `${unit} active`).toBe(
          snapshot.services[unit].active
        );
      }
      expect(
        fs
          .readdirSync(env.MOTO_DEPLOY_ROOT)
          .filter((name) => name.startsWith(".current.rollback"))
      ).toEqual([]);
    };
    const expectUnrelatedUntouched = (log: string) => {
      expect(log).not.toContain(UNRELATED_UNIT);
      expect(serviceState(UNRELATED_UNIT, "enabled")).toBe("enabled");
      expect(serviceState(UNRELATED_UNIT, "active")).toBe("active");
    };
    const expectNoSecret = (output: string) => {
      expect(output).not.toContain("synthetic-harden-secret-not-real");
    };
    return {
      root,
      env,
      envDir,
      unitDir,
      taskDb,
      aiDb,
      credentialFile,
      localMarker,
      legacyDir,
      rollback,
      serviceState,
      expectPersistentStatePreserved,
      expectDeploymentRestored,
      expectUnrelatedUntouched,
      expectNoSecret,
    };
  }

  test("activation failure restores previous release, configuration, units, and service states", () => {
    const fx = makeRollbackFixture("activation-failure");
    const beforeLogLength = fakeLog(fx.root).length;
    const result = fx.rollback({ FAKE_SYSTEMCTL_RESTART_FAIL_COUNT: "1" });
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("rollback failed during rollback activation");
    expect(`${result.stdout}\n${result.stderr}`).toContain("rollback recovery complete");
    fx.expectDeploymentRestored();
    fx.expectPersistentStatePreserved();
    fx.expectUnrelatedUntouched(fakeLog(fx.root).slice(beforeLogLength));
    expect(fs.existsSync(fx.legacyDir)).toBe(true);
    expect(fs.existsSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-hdu222"))).toBe(
      true
    );
    fx.expectNoSecret(`${result.stdout}\n${result.stderr}`);
  }, 30000);

  test("failure during legacy service disable recovers before release activation", () => {
    const fx = makeRollbackFixture("disable-failure");
    const result = fx.rollback({ FAKE_SYSTEMCTL_DISABLE_FAIL_COUNT: "1" });
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("failed to stop/disable workspace publisher for legacy rollback");
    expect(`${result.stdout}\n${result.stderr}`).toContain("rollback recovery complete");
    fx.expectDeploymentRestored();
    fx.expectPersistentStatePreserved();
    fx.expectUnrelatedUntouched(fakeLog(fx.root));
    expect(result.stdout).not.toContain("rollback complete to");
    fx.expectNoSecret(`${result.stdout}\n${result.stderr}`);
  }, 30000);

  test("bounded post-activation health verification failure restores deployment and reports failure", () => {
    const fx = makeRollbackFixture("verification-failure");
    const beforeLogLength = fakeLog(fx.root).length;
    const result = fx.rollback({ FAKE_CURL_HEALTH_FAIL_COUNT: "1" });
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("rollback post-activation health verification failed");
    expect(result.stderr).toContain("loopback API health check failed");
    expect(`${result.stdout}\n${result.stderr}`).toContain("rollback recovery complete");
    const delta = fakeLog(fx.root).slice(beforeLogLength);
    expect(delta).toContain("curl -fsS --max-time 3 http://127.0.0.1:3000/api/health");
    fx.expectDeploymentRestored();
    fx.expectPersistentStatePreserved();
    fx.expectUnrelatedUntouched(delta);
    fx.expectNoSecret(`${result.stdout}\n${result.stderr}`);

    // Persistent health failure during automatic recovery must block recovery confirmation.
    const second = fx.rollback({ FAKE_CURL_HEALTH_FAIL: "1" });
    expect(second.code).not.toBe(0);
    expect(second.stderr).toContain("rollback recovery failed with");
    expect(second.stderr).toContain("recovery health verification failed");
    expect(second.stderr).toContain("loopback API health check failed after recovery");
    expect(second.stderr).toContain("Manual recovery required");
    expect(`${second.stdout}\n${second.stderr}`).not.toContain("rollback recovery complete");
    fx.expectDeploymentRestored();
    fx.expectPersistentStatePreserved();
    fx.expectNoSecret(`${second.stdout}\n${second.stderr}`);
  }, 30000);

  test("recovery failure reports all failures and manual guidance while restoring files and preserving state", () => {
    const fx = makeRollbackFixture("recovery-failure");
    const beforeLogLength = fakeLog(fx.root).length;
    const result = fx.rollback({
      FAKE_SYSTEMCTL_RESTART_FAIL: "1",
      FAKE_SYSTEMCTL_START_FAIL: "1",
    });
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("rollback recovery failed with");
    expect(result.stderr).toContain("rollback recovery:");
    expect(result.stderr).toContain("recovery incomplete");
    expect(result.stderr).toContain("Manual recovery required");
    expect(result.stderr).toContain("Persistent task/AI usage state, credentials, and unrelated services");
    expect(result.stderr).toContain("docs/production-deployment.md");
    expect(`${result.stdout}\n${result.stderr}`).not.toContain("rollback recovery complete");
    expect(result.stdout).not.toContain("rollback complete to");
    // Independent artifact restoration still succeeds even when service restoration fails.
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(
      "releases/2.0.0-hdu222"
    );
    expect(fs.existsSync(fx.legacyDir)).toBe(true);
    expect(fs.readFileSync(path.join(fx.envDir, "ai-usage-publisher.env"), "utf8")).toContain(
      "MOTO_AI_USAGE_OPENCODE_ENABLED=true"
    );
    expect(fs.readFileSync(path.join(fx.envDir, "collector.env"), "utf8")).toContain(
      `MOTO_AI_USAGE_METADATA_DIR=`
    );
    expect(fs.readFileSync(path.join(fx.unitDir, AI_UNIT), "utf8")).toContain("LoadCredential=");
    fx.expectPersistentStatePreserved();
    fx.expectUnrelatedUntouched(fakeLog(fx.root).slice(beforeLogLength));
    fx.expectNoSecret(`${result.stdout}\n${result.stderr}`);
  }, 30000);

  test("refuses rollback across incompatible task or AI usage database schemas before mutation", () => {
    const fx = makeRollbackFixture("schema-guard");
    const beforeCurrent = fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"));
    const beforeTask = fs.readFileSync(fx.taskDb);
    const beforeAi = fs.readFileSync(fx.aiDb);
    const beforeLog = fakeLog(fx.root);
    const beforeCollectorEnv = fs.readFileSync(path.join(fx.envDir, "collector.env"), "utf8");
    const beforeApiEnv = fs.readFileSync(path.join(fx.envDir, "api.env"), "utf8");

    const taskResult = run("sqlite3", [fx.taskDb, "PRAGMA user_version = 2;"]);
    expect(taskResult.code).toBe(0);
    const taskSchemaBytes = fs.readFileSync(fx.taskDb);
    const beforeTaskFailureLog = fakeLog(fx.root);
    const taskRollback = fx.rollback({});
    expect(taskRollback.code).not.toBe(0);
    expect(taskRollback.stderr).toContain("supports task schema version 1");
    expect(taskRollback.stderr).toContain("live task database is schema version 2");
    expect(taskRollback.stderr).toContain("refusing unsafe rollback");
    expect(fs.readFileSync(fx.taskDb)).toEqual(taskSchemaBytes);
    expect(fs.readFileSync(fx.aiDb)).toEqual(beforeAi);
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(beforeCurrent);
    expect(fs.readFileSync(path.join(fx.envDir, "collector.env"), "utf8")).toBe(beforeCollectorEnv);
    expect(fs.readFileSync(path.join(fx.envDir, "api.env"), "utf8")).toBe(beforeApiEnv);
    expect(fakeLog(fx.root).slice(beforeLog.length)).toBe("");
    expect(fakeLog(fx.root).slice(beforeTaskFailureLog.length)).toBe("");

    expect(run("sqlite3", [fx.taskDb, "PRAGMA user_version = 1;"]).code).toBe(0);
    expect(run("sqlite3", [fx.aiDb, "PRAGMA user_version = 2;"]).code).toBe(0);
    const aiSchemaBytes = fs.readFileSync(fx.aiDb);
    const taskRestoredBytes = fs.readFileSync(fx.taskDb);
    const aiCapableDir = path.join(fx.env.MOTO_DEPLOY_ROOT, "releases", "1.5.0-hda111");
    fs.cpSync(
      path.join(fx.env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-hdu222"),
      aiCapableDir,
      { recursive: true }
    );
    const beforeAiFailureLog = fakeLog(fx.root);
    const aiRollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.5.0-hda111"],
      fx.env
    );
    expect(aiRollback.code).not.toBe(0);
    expect(aiRollback.stderr).toContain("supports AI usage schema version 1");
    expect(aiRollback.stderr).toContain("live AI usage database is schema version 2");
    expect(aiRollback.stderr).toContain("refusing unsafe rollback");
    expect(fs.readFileSync(fx.taskDb)).toEqual(taskRestoredBytes);
    expect(fs.readFileSync(fx.aiDb)).toEqual(aiSchemaBytes);
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(beforeCurrent);
    expect(fakeLog(fx.root).slice(beforeAiFailureLog.length)).toBe("");

    expect(run("sqlite3", [fx.aiDb, "PRAGMA user_version = 1;"]).code).toBe(0);
    const compatibleTaskBytes = fs.readFileSync(fx.taskDb);
    const compatibleAiBytes = fs.readFileSync(fx.aiDb);
    const compatible = fx.rollback({});
    expect(compatible.code, `${compatible.stdout}\n${compatible.stderr}`).toBe(0);
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(
      "releases/1.0.0-hdl111"
    );
    expect(fs.readFileSync(fx.taskDb)).toEqual(compatibleTaskBytes);
    expect(fs.readFileSync(fx.aiDb)).toEqual(compatibleAiBytes);
    expect(fs.existsSync(fx.legacyDir)).toBe(true);
    expect(fs.existsSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-hdu222"))).toBe(
      true
    );
    expect(fs.existsSync(fx.taskDb + "-wal")).toBe(false);
    expect(fs.existsSync(fx.taskDb + "-shm")).toBe(false);
    expect(fs.existsSync(fx.aiDb + "-wal")).toBe(false);
    expect(fs.existsSync(fx.aiDb + "-shm")).toBe(false);
    expect(fs.statSync(fx.taskDb).mode & 0o777).toBe(0o600);
    expect(fs.statSync(fx.aiDb).mode & 0o777).toBe(0o600);
    expect(fs.readFileSync(fx.credentialFile, "utf8")).toContain("synthetic-harden-secret");
    expect(fs.existsSync(fx.localMarker)).toBe(true);
    expect(beforeTask).not.toEqual(taskSchemaBytes);
  }, 30000);
  test("prepares fallback releases from source checkout metadata without replacing retained releases", () => {
    const outputRoot = makeTemp("fallback-package");
    const staticRoot = makeTemp("fallback-static");
    makeStaticDir(staticRoot);
    const env = testEnv(outputRoot);
    const retainedDir = path.join(env.MOTO_DEPLOY_ROOT, "releases", "0.1.0-761bcd7");
    fs.mkdirSync(retainedDir, { recursive: true });
    const retainedManifestPath = path.join(retainedDir, "release.json");
    fs.writeFileSync(retainedManifestPath, '{"retained":"do-not-modify"}\n');
    const sourceRepo = makeSourceRepo("fallback-761bcd7", 1, 1, "0.1.0");
    const packaged = runScript("package-release.sh", [
      "--source-repo",
      sourceRepo,
      "--output-root",
      env.MOTO_DEPLOY_ROOT,
      "--release-name",
      "0.1.0-761bcd7-fallback",
      "--version",
      "0.1.0",
      "--git-commit",
      "761bcd7",
      "--api-bin",
      compatibleStub(),
      "--collector-bin",
      compatibleStub(),
      "--publisher-bin",
      compatibleStub(),
      "--docker-publisher-bin",
      compatibleStub(),
      "--ai-usage-publisher-bin",
            compatibleStub(),
      "--workspace-operator-bin",
            compatibleStub(),
      "--static-dir",
      path.join(staticRoot, "web-build"),
    ]);
    expect(packaged.code, `${packaged.stdout}\n${packaged.stderr}`).toBe(0);
    expect(fs.existsSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(false);
    expect(fs.readFileSync(retainedManifestPath, "utf8")).toBe('{"retained":"do-not-modify"}\n');
    const fallbackManifest = JSON.parse(
      fs.readFileSync(
        path.join(env.MOTO_DEPLOY_ROOT, "releases", "0.1.0-761bcd7-fallback", "release.json"),
        "utf8"
      )
    );
    expect(fallbackManifest.version).toBe("0.1.0");
    expect(fallbackManifest.git_commit).toBe("761bcd7");
    expect(fallbackManifest.release).toBe("0.1.0-761bcd7-fallback");
    expect(fallbackManifest.task_schema_version).toBe(1);
    expect(fallbackManifest.ai_usage_schema_version).toBe(1);

    // Packaging metadata is derived from the source checkout, not hardcoded.
    const schemaSource = makeSourceRepo("schema-source", 4, 7, "0.2.0");
    const schemaPackaged = runScript("package-release.sh", [
      "--source-repo",
      schemaSource,
      "--output-root",
      env.MOTO_DEPLOY_ROOT,
      "--release-name",
      "0.2.0-schema-source-check",
      "--api-bin",
      compatibleStub(),
      "--collector-bin",
      compatibleStub(),
      "--publisher-bin",
      compatibleStub(),
      "--docker-publisher-bin",
      compatibleStub(),
      "--ai-usage-publisher-bin",
            compatibleStub(),
      "--workspace-operator-bin",
            compatibleStub(),
      "--static-dir",
      path.join(staticRoot, "web-build"),
    ]);
    expect(schemaPackaged.code, `${schemaPackaged.stdout}\n${schemaPackaged.stderr}`).toBe(0);
    const schemaManifest = JSON.parse(
      fs.readFileSync(
        path.join(env.MOTO_DEPLOY_ROOT, "releases", "0.2.0-schema-source-check", "release.json"),
        "utf8"
      )
    );
    expect(schemaManifest.task_schema_version).toBe(4);
    expect(schemaManifest.ai_usage_schema_version).toBe(7);
  }, 30000);

  test("refuses legacy unmetadata retained release until a compatible fallback release is prepared from source", () => {
    const fx = makeRollbackFixture("legacy-metadata");
    const oldRetainedDir = path.join(fx.env.MOTO_DEPLOY_ROOT, "releases", "0.1.0-761bcd7");
    fs.cpSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-hdu222"), oldRetainedDir, {
      recursive: true,
    });
    rewriteReleaseManifest(oldRetainedDir, (manifest) => {
      manifest.release = "0.1.0-761bcd7";
      manifest.version = "0.1.0";
      manifest.git_commit = "761bcd7";
      delete manifest.task_schema_version;
      delete manifest.ai_usage_schema_version;
    });
    const oldManifestPath = path.join(oldRetainedDir, "release.json");
    const oldManifestBytes = fs.readFileSync(oldManifestPath);
    const oldSumsBytes = fs.readFileSync(path.join(oldRetainedDir, "SHA256SUMS"));
    const beforeLog = fakeLog(fx.root);
    const beforeCurrent = fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"));
    const beforeEnv = fs.readFileSync(path.join(fx.envDir, "api.env"), "utf8");
    const legacyRollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "0.1.0-761bcd7"],
      fx.env
    );
    expect(legacyRollback.code).not.toBe(0);
    expect(legacyRollback.stderr).toContain("lacks task_schema_version metadata");
    expect(legacyRollback.stderr).toContain("Do not modify retained release manifests");
    expect(legacyRollback.stderr).toContain("compatible fallback release");
    expect(fakeLog(fx.root).slice(beforeLog.length)).toBe("");
    expect(fs.readFileSync(oldManifestPath)).toEqual(oldManifestBytes);
    expect(fs.readFileSync(path.join(oldRetainedDir, "SHA256SUMS"))).toEqual(oldSumsBytes);
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(beforeCurrent);
    expect(fs.readFileSync(path.join(fx.envDir, "api.env"), "utf8")).toBe(beforeEnv);
    fx.expectPersistentStatePreserved();

    // Prepare a new fallback release from the original source commit using truthful schema metadata.
    const fallbackSource = makeSourceRepo("legacy-fallback", 1, 1, "0.1.0");
    const staticRoot = makeTemp("legacy-fallback-static");
    makeStaticDir(staticRoot);
    const packaged = runScript("package-release.sh", [
      "--source-repo",
      fallbackSource,
      "--output-root",
      fx.env.MOTO_DEPLOY_ROOT,
      "--release-name",
      "0.1.0-761bcd7-fallback",
      "--version",
      "0.1.0",
      "--git-commit",
      "761bcd7",
      "--api-bin",
      compatibleStub(),
      "--collector-bin",
      compatibleStub(),
      "--publisher-bin",
      compatibleStub(),
      "--docker-publisher-bin",
      compatibleStub(),
      "--ai-usage-publisher-bin",
            compatibleStub(),
      "--workspace-operator-bin",
            compatibleStub(),
      "--static-dir",
      path.join(staticRoot, "web-build"),
    ]);
    expect(packaged.code, `${packaged.stdout}\n${packaged.stderr}`).toBe(0);
    expect(fs.readFileSync(oldManifestPath)).toEqual(oldManifestBytes);
    const fallbackRollback = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "0.1.0-761bcd7-fallback"],
      fx.env
    );
    expect(fallbackRollback.code, `${fallbackRollback.stdout}\n${fallbackRollback.stderr}`).toBe(0);
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(
      "releases/0.1.0-761bcd7-fallback"
    );
    expect(fs.readFileSync(oldManifestPath)).toEqual(oldManifestBytes);
    expect(fs.existsSync(oldRetainedDir)).toBe(true);
    fx.expectPersistentStatePreserved();
  }, 40000);

  test("refuses rollback that could migrate a database beyond previous release recovery support", () => {
    const fx = makeRollbackFixture("migration-guard");
    const migrationSource = makeSourceRepo("migration-target", 2, 1, "1.5.0");
    const staticRoot = makeTemp("migration-static");
    makeStaticDir(staticRoot);
    const packaged = runScript("package-release.sh", [
      "--source-repo",
      migrationSource,
      "--output-root",
      fx.env.MOTO_DEPLOY_ROOT,
      "--release-name",
      "1.5.0-mig222",
      "--api-bin",
      compatibleStub(),
      "--collector-bin",
      compatibleStub(),
      "--publisher-bin",
      compatibleStub(),
      "--docker-publisher-bin",
      compatibleStub(),
      "--ai-usage-publisher-bin",
            compatibleStub(),
      "--workspace-operator-bin",
            compatibleStub(),
      "--static-dir",
      path.join(staticRoot, "web-build"),
    ]);
    expect(packaged.code, `${packaged.stdout}\n${packaged.stderr}`).toBe(0);
    const beforeCurrent = fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"));
    const beforeTask = fs.readFileSync(fx.taskDb);
    const beforeLog = fakeLog(fx.root);
    const result = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.5.0-mig222"],
      fx.env
    );
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("may migrate task database from schema version 1 to 2");
    expect(result.stderr).toContain("previous release 2.0.0-hdu222 supports only task schema version 1");
    expect(result.stderr).toContain("automatic recovery to the previous release");
    expect(fs.readFileSync(fx.taskDb)).toEqual(beforeTask);
    expect(fs.readlinkSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "current"))).toBe(beforeCurrent);
    expect(fakeLog(fx.root).slice(beforeLog.length)).toBe("");
    fx.expectPersistentStatePreserved();

    // A previous release supporting the target schema makes the migration window safe.
    const previousFutureDir = path.join(fx.env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-future");
    fs.cpSync(path.join(fx.env.MOTO_DEPLOY_ROOT, "releases", "2.0.0-hdu222"), previousFutureDir, {
      recursive: true,
    });
    rewriteReleaseManifest(previousFutureDir, (manifest) => {
      manifest.release = "2.0.0-future";
      manifest.task_schema_version = 2;
      manifest.ai_usage_schema_version = 1;
    });
    const currentLink = path.join(fx.env.MOTO_DEPLOY_ROOT, "current");
    fs.rmSync(currentLink);
    fs.symlinkSync("releases/2.0.0-future", currentLink);
    const allowed = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.5.0-mig222", "--no-start"],
      fx.env
    );
    expect(allowed.code, `${allowed.stdout}\n${allowed.stderr}`).toBe(0);
    expect(fs.readlinkSync(currentLink)).toBe("releases/1.5.0-mig222");
    expect(fs.readFileSync(fx.taskDb)).toEqual(beforeTask);
    fx.expectPersistentStatePreserved();
  }, 40000);

});

describe("Jobs deployment schema compatibility guards", () => {
  const TEST_JOB_PHC =
    "$argon2id$v=19$m=65536,t=3,p=1$c2FsdHNhbHRzYWx0c2FsdA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

  function makeJobsCredentialFixture(root: string) {
    const file = path.join(root, "jobs-credential.phc");
    fs.writeFileSync(file, `${TEST_JOB_PHC}\n`);
    fs.chmodSync(file, 0o600);
    const worktreeRoot = path.join(root, "moto-dev-center-worktrees");
    fs.mkdirSync(worktreeRoot, { recursive: true });
    return { file, worktreeRoot };
  }

  function makeJobsGuardFixture(label: string, scriptPath = path.join(SCRIPTS, "deploy-production.sh")) {
    const root = makeTemp(`jobs-guard-${label}-root`);
    const artifact = makeTemp(`jobs-guard-${label}-artifact`);
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    const legacySource = makeSourceRepo(`jobs-schema1-${label}`, 1, 1);
    expect(packageRelease(artifact, "1.0.0", "jg111", false, legacySource).code).toBe(0);
    expect(packageRelease(artifact, "2.0.0", "jg222", false, legacySource).code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const jobsStateDir = path.join(root, "var-lib-jobs");
    const env = admin.env(root, {
      MOTO_SERVICE_USER_API: humanUser,
      MOTO_DEPLOY_JOBS_STATE_DIR: jobsStateDir,
      MOTO_DEPLOY_ROLLBACK_HEALTH_ATTEMPTS: "1",
      MOTO_DEPLOY_ROLLBACK_HEALTH_INTERVAL_SECS: "0",
      MOTO_DEPLOY_ROLLBACK_HEALTH_TIMEOUT_SECS: "1",
    });
    const runDeploy = (args: string[]) => run("bash", [scriptPath, ...args], env);
    const install = runDeploy(
      ["install", "--source-root", path.join(artifact, "opt"), "--release", "2.0.0-jg222", "--no-start"]
    );
    expect(install.code, `${install.stdout}\n${install.stderr}`).toBe(0);
    fs.cpSync(
      path.join(artifact, "opt", "releases", "1.0.0-jg111"),
      path.join(env.MOTO_DEPLOY_ROOT, "releases", "1.0.0-jg111"),
      { recursive: true }
    );
    fs.mkdirSync(jobsStateDir, { recursive: true });
    fs.chmodSync(jobsStateDir, 0o700);
    const jobsDb = createSqliteFixture(path.join(jobsStateDir, "jobs.sqlite3"), 1);
    fs.chmodSync(jobsDb, 0o600);
    const apiEnvPath = path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env");
    fs.appendFileSync(apiEnvPath, "MOTO_JOBS_ENABLED=false\n");
    return {
      root,
      artifact,
      env,
      jobsDb,
      jobsStateDir,
      apiEnvPath,
      deployRoot: env.MOTO_DEPLOY_ROOT,
      run: runDeploy,
      rollback: (extra: string[] = []) =>
        runDeploy(["rollback", "--release", "1.0.0-jg111", "--no-start", ...extra]),
    };
  }

  test("preopens the reviewed helper for direct, setpriv, and runuser launchers", () => {
    const deploy = fs.readFileSync(path.join(SCRIPTS, "deploy-production.sh"), "utf8");
    const start = deploy.indexOf("read_jobs_schema_version() {");
    const end = deploy.indexOf("\nvalidate_release_schema_compatibility() {", start);
    expect(start).toBeGreaterThanOrEqual(0);
    expect(end).toBeGreaterThan(start);
    const reader = deploy.slice(start, end);
    expect(reader.match(/-I - --db/g)).toHaveLength(3);
    expect(reader.match(/< "\$helper"/g)).toHaveLength(3);
    expect(reader).toContain('setpriv --reuid "$owner_uid" --regid "$owner_uid" --clear-groups');
    expect(reader).toContain('owner_account="$(jobs_owner_account_name "$owner_uid" "$label")"');
    expect(reader).toContain('runuser --user "$owner_account"');
    expect(reader).not.toContain('runuser --user "#');
    expect(reader).toContain('--expected-uid "$owner_uid"');
    expect(reader).not.toContain('-I "$helper"');
    expect(reader).toContain('path_has_symlink_component "$helper"');
    expect(reader).toContain('helper_mode="$(stat -c');
  });

  test("resolves a canonical runuser account and rejects unsafe UID mappings", () => {
    const deploy = fs.readFileSync(path.join(SCRIPTS, "deploy-production.sh"), "utf8");
    const start = deploy.indexOf("jobs_owner_account_name() {");
    const end = deploy.indexOf("\nread_jobs_schema_version() {", start);
    expect(start).toBeGreaterThanOrEqual(0);
    expect(end).toBeGreaterThan(start);
    const root = makeTemp("jobs-owner-account");
    const bin = path.join(root, "bin");
    fs.mkdirSync(bin, { recursive: true });
    const harness = path.join(root, "resolve.sh");
    fs.writeFileSync(
      harness,
      `#!/usr/bin/env bash
set -euo pipefail
fail() { echo "ERROR: $*" >&2; exit 1; }
${deploy.slice(start, end)}
jobs_owner_account_name "$1" job
`
    );
    const getent = path.join(bin, "getent");
    fs.writeFileSync(
      getent,
      `#!/usr/bin/env bash
set -euo pipefail
[[ "$#" -eq 2 && "$1" == "passwd" ]] || exit 2
case "$2" in
  65534)
    [[ -n "\${NUMERIC_ENTRY:-}" ]] || exit 2
    printf '%s\\n' "$NUMERIC_ENTRY"
    ;;
  nobody)
    [[ -n "\${NAME_ENTRY:-}" ]] || exit 2
    printf '%s\\n' "$NAME_ENTRY"
    ;;
  *) exit 2 ;;
esac
`
    );
    fs.chmodSync(getent, 0o755);
    const canonical = "nobody:x:65534:65534:nobody:/nonexistent:/usr/bin/nologin";
    const cases: Array<{
      label: string;
      uid: string;
      numeric?: string;
      name?: string;
      expected?: string;
    }> = [
      { label: "canonical", uid: "65534", numeric: canonical, name: canonical, expected: "nobody" },
      { label: "missing", uid: "65534", name: canonical },
      { label: "ambiguous numeric", uid: "65534", numeric: `${canonical}\n${canonical}`, name: canonical },
      { label: "root uid", uid: "0" },
      { label: "root mapping", uid: "65534", numeric: "root:x:0:0:root:/root:/bin/bash", name: canonical },
      { label: "malformed account", uid: "65534", numeric: ":x:65534:65534::/:/", name: canonical },
      { label: "mismatched numeric uid", uid: "65534", numeric: "nobody:x:65533:65534::/:/", name: canonical },
      { label: "mismatched reverse uid", uid: "65534", numeric: canonical, name: "nobody:x:65535:65534::/:/" },
      { label: "ambiguous reverse", uid: "65534", numeric: canonical, name: `${canonical}\n${canonical}` },
    ];
    for (const item of cases) {
      const result = run("bash", [harness, item.uid], {
        PATH: `${bin}:/usr/bin:/bin`,
        NUMERIC_ENTRY: item.numeric ?? "",
        NAME_ENTRY: item.name ?? "",
      });
      if (item.expected) {
        expect(result.code, `${item.label}: ${result.stderr}`).toBe(0);
        expect(result.stdout).toBe(item.expected);
        expect(result.stderr).toBe("");
      } else {
        expect(result.code, `${item.label}: unexpectedly accepted ${result.stdout}`).not.toBe(0);
        expect(result.stdout).toBe("");
      }
    }
  });

  test("uses a preopened helper beneath a 0700 checkout across Jobs operation guards", () => {
    const privateRoot = makeTemp("jobs-private-checkout");
    const privateCheckout = path.join(privateRoot, "checkout");
    fs.mkdirSync(privateCheckout, { recursive: true });
    fs.chmodSync(privateCheckout, 0o700);
    fs.cpSync(path.join(REPO_ROOT, "deploy"), path.join(privateCheckout, "deploy"), {
      recursive: true,
    });
    const privateScript = path.join(privateCheckout, "deploy", "scripts", "deploy-production.sh");
    const helper = path.join(privateCheckout, "deploy", "scripts", "read-jobs-schema-version.py");
    const fx = makeJobsGuardFixture("private-checkout", privateScript);
    const credential = makeJobsCredentialFixture(fx.root);
    expect(fs.statSync(privateCheckout).mode & 0o777).toBe(0o700);

    const enable = fx.run([
      "configure", "--enable-jobs",
      "--jobs-trusted-origin", "https://jobs.tailnet.ts.net",
      "--jobs-worktree-root", credential.worktreeRoot,
      "--jobs-credential-file", credential.file,
      "--accept-single-operator-tailnet-trust",
      "--no-start",
    ]);
    expect(enable.code, `${enable.stdout}\n${enable.stderr}`).toBe(0);

    const snapshot = () => ({
      current: fs.readlinkSync(path.join(fx.deployRoot, "current")),
      apiEnv: fs.readFileSync(fx.apiEnvPath),
      jobsDb: fs.readFileSync(fx.jobsDb),
      jobsDbMode: fs.statSync(fx.jobsDb).mode & 0o777,
      jobsStateMode: fs.statSync(fx.jobsStateDir).mode & 0o777,
      credential: fs.readFileSync(credential.file),
      serviceLog: fakeLog(fx.root)
        .split("\n")
        .filter((line) => /^systemctl (daemon-reload|restart|start|stop|enable|disable)/.test(line))
        .join("\n"),
    });
    const before = snapshot();
    const operations: Array<{ args: string[]; label: string }> = [
      { label: "validation", args: ["validate"] },
      { label: "install preview", args: ["install", "--release", "2.0.0-jg222", "--dry-run"] },
      { label: "upgrade preview", args: ["upgrade", "--release", "2.0.0-jg222", "--dry-run"] },
      { label: "rollback preview", args: ["rollback", "--release", "1.0.0-jg111", "--dry-run"] },
      {
        label: "credential rotation preview",
        args: [
          "configure", "--rotate-jobs-credential",
          "--jobs-credential-file", credential.file,
          "--dry-run",
        ],
      },
    ];
    for (const operation of operations) {
      const result = fx.run(operation.args);
      expect(result.code, `${operation.label}: ${result.stdout}\n${result.stderr}`).toBe(0);
      expect(snapshot(), operation.label).toEqual(before);
    }

    expect(run("sqlite3", [fx.jobsDb, "PRAGMA user_version = 2;"]).code).toBe(0);
    const invalidBefore = snapshot();
    const invalid = fx.run(["validate"]);
    expect(invalid.code).not.toBe(0);
    expect(invalid.stderr).toContain("live job database is schema version 2");
    expect(snapshot()).toEqual(invalidBefore);
    expect(run("sqlite3", [fx.jobsDb, "PRAGMA user_version = 1;"]).code).toBe(0);

    const missingBefore = snapshot();
    fs.renameSync(helper, `${helper}.held`);
    const missing = fx.run(["validate"]);
    expect(missing.code).not.toBe(0);
    expect(missing.stderr).toContain("missing reviewed job schema helper");
    expect(snapshot()).toEqual(missingBefore);
    fs.renameSync(`${helper}.held`, helper);

    fs.chmodSync(helper, 0o000);
    const unreadable = fx.run(["validate"]);
    expect(unreadable.code).not.toBe(0);
    expect(unreadable.stderr).toContain("schema version could not be read as its owner");
    expect(snapshot()).toEqual(missingBefore);
    fs.chmodSync(helper, 0o666);
    const writable = fx.run(["validate"]);
    expect(writable.code).not.toBe(0);
    expect(writable.stderr).toContain("must not be group/world writable");
    expect(snapshot()).toEqual(missingBefore);
    expect(missing.stdout + missing.stderr + unreadable.stdout + unreadable.stderr).not.toContain(
      "SENSITIVE_JOB_INSTRUCTIONS"
    );
  }, 50000);

  test("refuses incompatible, unknown, and forward-migration-unsafe job schemas before mutation", () => {
    const fx = makeJobsGuardFixture("guard");
    const beforeCurrent = fs.readlinkSync(path.join(fx.deployRoot, "current"));
    const beforeApiEnv = fs.readFileSync(fx.apiEnvPath, "utf8");
    const beforeLog = fakeLog(fx.root);

    expect(run("sqlite3", [fx.jobsDb, "PRAGMA user_version = 2;"]).code).toBe(0);
    const incompatibleBytes = fs.readFileSync(fx.jobsDb);
    const refused = fx.rollback();
    expect(refused.code).not.toBe(0);
    expect(refused.stderr).toContain("supports job schema version 1, but live job database is schema version 2");
    expect(refused.stderr).toContain("refusing unsafe transition");
    expect(fs.readFileSync(fx.jobsDb)).toEqual(incompatibleBytes);
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe(beforeCurrent);
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toBe(beforeApiEnv);
    expect(fakeLog(fx.root).slice(beforeLog.length)).toBe("");

    const upgradeRefused = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "2.0.0-jg222", "--no-start"],
      fx.env
    );
    expect(upgradeRefused.code).not.toBe(0);
    expect(upgradeRefused.stderr).toContain("live job database is schema version 2");
    expect(fs.readFileSync(fx.jobsDb)).toEqual(incompatibleBytes);

    expect(run("sqlite3", [fx.jobsDb, "PRAGMA user_version = 1;"]).code).toBe(0);
    const compatibleBytes = fs.readFileSync(fx.jobsDb);
    const allowed = fx.rollback();
    expect(allowed.code, `${allowed.stdout}\n${allowed.stderr}`).toBe(0);
    expect(fs.readFileSync(fx.jobsDb)).toEqual(compatibleBytes);
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/1.0.0-jg111");

    const unknownDir = path.join(fx.deployRoot, "releases", "1.5.0-jg-unknown");
    fs.cpSync(path.join(fx.deployRoot, "releases", "1.0.0-jg111"), unknownDir, { recursive: true });
    rewriteReleaseManifest(unknownDir, (manifest) => {
      manifest.release = "1.5.0-jg-unknown";
      delete manifest.job_schema_version;
    });
    const unknown = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.5.0-jg-unknown", "--no-start"],
      fx.env
    );
    expect(unknown.code).not.toBe(0);
    expect(unknown.stderr).toContain("lacks valid job_schema_version metadata");
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/1.0.0-jg111");
    expect(fs.readFileSync(fx.jobsDb)).toEqual(compatibleBytes);

    const futureDir = path.join(fx.deployRoot, "releases", "1.6.0-jg-future");
    fs.cpSync(path.join(fx.deployRoot, "releases", "1.0.0-jg111"), futureDir, { recursive: true });
    rewriteReleaseManifest(futureDir, (manifest) => {
      manifest.release = "1.6.0-jg-future";
      manifest.job_schema_version = 2;
    });
    const beforeFutureLog = fakeLog(fx.root);
    const forward = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.6.0-jg-future", "--no-start"],
      fx.env
    );
    expect(forward.code).not.toBe(0);
    expect(forward.stderr).toContain("may migrate job database from schema version 1 to 2");
    expect(forward.stderr).toContain("supports only job schema version 1");
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/1.0.0-jg111");
    expect(fakeLog(fx.root).slice(beforeFutureLog.length)).toBe("");
  }, 40000);

  function prepareJobsBaseline(fx: ReturnType<typeof makeJobsGuardFixture>) {
    const packaged = packageRelease(fx.artifact, "2.1.0", "jg-baseline");
    expect(packaged.code, packaged.stderr).toBe(0);
    return path.join(fx.artifact, "opt", "releases", "2.1.0-jg-baseline");
  }

  test("a non-migrating baseline accepts schema 1 then schema 2, but legacy recovery cannot open 2", () => {
    const fx = makeJobsGuardFixture("deferred");
    prepareJobsBaseline(fx);
    const args = ["upgrade", "--source-root", path.join(fx.artifact, "opt"), "--release", "2.1.0-jg-baseline", "--no-start"];
    fs.appendFileSync(fx.apiEnvPath, "MOTO_JOBS_EXECUTION_ENABLED=true\n");
    const original = fs.readFileSync(fx.jobsDb);
    const dryRun = fx.run([...args, "--dry-run"]);
    expect(dryRun.code, dryRun.stderr).toBe(0);
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/2.0.0-jg222");
    const upgraded = fx.run(args);
    expect(upgraded.code, upgraded.stderr).toBe(0);
    expect(fs.readFileSync(fx.jobsDb)).toEqual(original);
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/2.1.0-jg-baseline");

    expect(run("sqlite3", [fx.jobsDb, "PRAGMA user_version = 2; CREATE TABLE evidence (id); INSERT INTO evidence VALUES (7);"]).code).toBe(0);
    const versionTwo = fs.readFileSync(fx.jobsDb);
    const baseline = fx.run(["rollback", "--release", "2.1.0-jg-baseline", "--no-start", "--dry-run"]);
    expect(baseline.code, baseline.stderr).toBe(0);
    const incompatible = fx.rollback();
    expect(incompatible.code).not.toBe(0);
    expect(incompatible.stderr).toContain("live job database is schema version 2");
    expect(fs.readFileSync(fx.jobsDb)).toEqual(versionTwo);
  }, 40000);

  test("a compatible baseline does not authorize a legacy startup migration", () => {
    const fx = makeJobsGuardFixture("no-startup-migration");
    const baseline = prepareJobsBaseline(fx);
    const install = fx.run(["upgrade", "--source-root", path.join(fx.artifact, "opt"), "--release", path.basename(baseline), "--no-start"]);
    expect(install.code, install.stderr).toBe(0);
    const legacy = path.join(fx.deployRoot, "releases", "1.0.0-jg111");
    rewriteReleaseManifest(legacy, (manifest) => { manifest.job_schema_version = 2; });
    const refused = fx.rollback();
    expect(refused.code).not.toBe(0);
    expect(refused.stderr).toContain("startup migration is not authorized by an ordinary release transition");
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/2.1.0-jg-baseline");
    expect(run("sqlite3", [fx.jobsDb, "PRAGMA user_version;"]).stdout.trim()).toBe("1");
  }, 40000);

  test("a deferred transition fails closed if activation unexpectedly advances Jobs schema", () => {
    const fx = makeJobsGuardFixture("unexpected-migration");
    fx.env.TMPDIR = fx.root;
    prepareJobsBaseline(fx);
    // Advance the fixture only as the new API becomes ready, not at systemctl
    // restart. An immediate-only schema read would miss this fault.
    const curl = path.join(fx.root, "fake-admin-bin", "curl");
    fs.renameSync(curl, `${curl}.original`);
    fs.writeFileSync(curl, `#!/usr/bin/env bash
set -euo pipefail
sqlite3 "$MOTO_DEPLOY_JOBS_STATE_DIR/jobs.sqlite3" 'PRAGMA user_version = 2; CREATE TABLE evidence (id); INSERT INTO evidence VALUES (7);'
exec "\${0}.original" "$@"
`, { mode: 0o755 });
    const result = fx.run(["upgrade", "--source-root", path.join(fx.artifact, "opt"), "--release", "2.1.0-jg-baseline"]);
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("unexpected Jobs schema 2 after non-migrating transition");
    expect(result.stderr).toContain("recovery incomplete; previous release was not selected");
    expect(result.stdout).not.toContain("upgrade complete");
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/2.1.0-jg-baseline");
    expect(fakeLog(fx.root)).toContain("systemctl disable --now moto-dev-center-api.service");
    expect(run("sqlite3", [fx.jobsDb, "PRAGMA user_version; SELECT id FROM evidence;"]).stdout.trim()).toBe("2\n7");
    expect(fx.rollback().code).not.toBe(0);
  }, 40000);

  test("failed baseline restart recovers to the previous release only while schema 1 is unchanged", () => {
    const fx = makeJobsGuardFixture("recover-unchanged");
    prepareJobsBaseline(fx);
    const before = fs.readFileSync(fx.jobsDb);
    const failed = runScript("deploy-production.sh", [
      "upgrade", "--source-root", path.join(fx.artifact, "opt"), "--release", "2.1.0-jg-baseline",
    ], { ...fx.env, FAKE_SYSTEMCTL_RESTART_FAIL_COUNT: "1" });
    expect(failed.code).not.toBe(0);
    expect(failed.stderr).not.toContain("recovery incomplete");
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/2.0.0-jg222");
    expect(fs.readFileSync(fx.jobsDb)).toEqual(before);
    expect(fakeLog(fx.root)).toContain("systemctl stop moto-dev-center-api.service");
    expect(fakeLog(fx.root)).not.toContain("systemctl disable --now moto-dev-center-api.service");
  }, 40000);

  test("malformed Jobs startup policy and unchecksummed policy cannot defer legacy guards", () => {
    const fx = makeJobsGuardFixture("invalid-defer");
    const baseline = prepareJobsBaseline(fx);
    const args = ["upgrade", "--source-root", path.join(fx.artifact, "opt"), "--release", "2.1.0-jg-baseline", "--dry-run"];
    for (const target of [undefined, 2, false, "null"]) {
      rewriteReleaseManifest(baseline, (manifest) => { manifest.job_schema_startup_migration_target = target; });
      const result = fx.run(args);
      expect(result.code).not.toBe(0);
      expect(result.stderr).toContain("invalid Jobs startup/schema policy");
    }
    rewriteReleaseManifest(baseline, (manifest) => { manifest.job_schema_startup_migration_target = null; });
    const sums = path.join(baseline, "SHA256SUMS");
    fs.writeFileSync(sums, fs.readFileSync(sums, "utf8").replace(/^.*  release\.json\n/m, ""));
    const result = fx.run(args);
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("Jobs schema policy and API binary must be checksummed");
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/2.0.0-jg222");
  }, 40000);

  test("refuses rollback to legacy release without job metadata when a Jobs database exists, but allows it when none exists", () => {
    const fx = makeJobsGuardFixture("legacy");
    const legacyDir = path.join(fx.deployRoot, "releases", "1.0.0-jg-legacy");
    fs.cpSync(path.join(fx.deployRoot, "releases", "1.0.0-jg111"), legacyDir, { recursive: true });
    rewriteReleaseManifest(legacyDir, (manifest) => {
      manifest.release = "1.0.0-jg-legacy";
      delete manifest.job_schema_version;
    });
    const beforeBytes = fs.readFileSync(fx.jobsDb);
    const refused = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.0.0-jg-legacy", "--no-start"],
      fx.env
    );
    expect(refused.code).not.toBe(0);
    expect(refused.stderr).toContain("lacks valid job_schema_version metadata");
    expect(fs.readFileSync(fx.jobsDb)).toEqual(beforeBytes);
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/2.0.0-jg222");

    fs.rmSync(fx.jobsDb);
    const allowed = runScript(
      "deploy-production.sh",
      ["rollback", "--release", "1.0.0-jg-legacy", "--no-start"],
      fx.env
    );
    expect(allowed.code, `${allowed.stdout}\n${allowed.stderr}`).toBe(0);
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/1.0.0-jg-legacy");
    expect(fs.existsSync(fx.jobsDb)).toBe(false);
  }, 40000);

  test("preserves Jobs database, credential configuration, ownership, and permissions through lifecycle", () => {
    const fx = makeJobsGuardFixture("preserve");
    const credential = makeJobsCredentialFixture(fx.root);
    const enable = runScript(
      "deploy-production.sh",
      [
        "configure", "--enable-jobs",
        "--jobs-trusted-origin", "https://jobs.tailnet.ts.net",
        "--jobs-worktree-root", credential.worktreeRoot,
        "--jobs-credential-file", credential.file,
        "--accept-single-operator-tailnet-trust",
        "--no-start",
      ],
      fx.env
    );
    expect(enable.code, `${enable.stdout}\n${enable.stderr}`).toBe(0);
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toContain("MOTO_JOBS_ENABLED=true");
    // Seed a committed WAL transaction with a sensitive instruction row.
    const seed = Bun.spawnSync(["sqlite3", fx.jobsDb], {
      stdin: Buffer.from(
        "PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS jobs (id TEXT PRIMARY KEY, instructions_json TEXT); " +
          "INSERT OR REPLACE INTO jobs VALUES ('job-1', 'SENSITIVE_JOB_INSTRUCTIONS'); " +
          "PRAGMA wal_checkpoint(TRUNCATE);"
      ),
      stdout: "pipe",
      stderr: "pipe",
    });
    expect(seed.exitCode).toBe(0);
    const dbBytes = fs.readFileSync(fx.jobsDb);
    const dirMode = fs.statSync(fx.jobsStateDir).mode & 0o777;
    const dbMode = fs.statSync(fx.jobsDb).mode & 0o777;
    const apiEnv = fs.readFileSync(fx.apiEnvPath, "utf8");
    const beforeSidecars = ["-wal", "-shm"].map((suffix) => ({
      suffix,
      exists: fs.existsSync(fx.jobsDb + suffix),
      mode: fs.existsSync(fx.jobsDb + suffix) ? fs.statSync(fx.jobsDb + suffix).mode & 0o777 : null,
      owner: fs.existsSync(fx.jobsDb + suffix) ? fs.statSync(fx.jobsDb + suffix).uid : null,
    }));
    expect(dirMode).toBe(0o700);
    expect(dbMode).toBe(0o600);

    const assertPreserved = () => {
      expect(fs.readFileSync(fx.jobsDb)).toEqual(dbBytes);
      expect(fs.statSync(fx.jobsStateDir).mode & 0o777).toBe(dirMode);
      expect(fs.statSync(fx.jobsDb).mode & 0o777).toBe(dbMode);
      expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toBe(apiEnv);
      for (const sidecar of beforeSidecars) {
        const path = fx.jobsDb + sidecar.suffix;
        if (fs.existsSync(path)) {
          const stat = fs.lstatSync(path);
          expect(stat.isFile() && !stat.isSymbolicLink()).toBe(true);
          expect(stat.mode & 0o777).toBe(0o600);
          expect(stat.uid).toBe(fs.statSync(fx.jobsDb).uid);
          if (sidecar.exists) {
            expect(stat.mode & 0o777).toBe(sidecar.mode);
            expect(stat.uid).toBe(sidecar.owner);
          }
        }
      }
    };

    const upgrade = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "2.0.0-jg222", "--no-start"],
      fx.env
    );
    expect(upgrade.code, `${upgrade.stdout}\n${upgrade.stderr}`).toBe(0);
    assertPreserved();

    const rollback = fx.rollback();
    expect(rollback.code, `${rollback.stdout}\n${rollback.stderr}`).toBe(0);
    assertPreserved();

    const failedUpgrade = runScript(
      "deploy-production.sh",
      ["upgrade", "--release", "2.0.0-jg222"],
      { ...fx.env, FAKE_SYSTEMCTL_RESTART_FAIL: "1" }
    );
    expect(failedUpgrade.code).not.toBe(0);
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe("releases/1.0.0-jg111");
    assertPreserved();

    const uninstall = runScript("deploy-production.sh", ["uninstall"], fx.env);
    expect(uninstall.code, `${uninstall.stdout}\n${uninstall.stderr}`).toBe(0);
    assertPreserved();
    expect(uninstall.stdout + uninstall.stderr).not.toContain("SENSITIVE_JOB_INSTRUCTIONS");
    expect(uninstall.stdout + uninstall.stderr).not.toContain("$argon2id");
  }, 40000);

  test("documents owner-safe Jobs backup and isolated restore without root live-database commands", () => {
    const doc = fs.readFileSync(path.join(REPO_ROOT, "docs", "production-deployment.md"), "utf8");
    expect(doc).toContain("dr-review-jobs-v1");
    expect(doc).toContain("2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045");
    expect(doc).toContain("--jobs-only");
    expect(doc).toContain("isolated restore");
    expect(doc).toContain("live production Jobs database replacement is out of scope");
    expect(doc).toContain("Retain a genuinely compatible rollback release before first Jobs activation");
    expect(doc).toContain("configure --enable-jobs");
    expect(doc).toContain("configure --rotate-jobs-credential");
    expect(doc).not.toContain("sudo sqlite3 /var/lib/moto-dev-center-jobs/jobs.sqlite3");
    const readme = fs.readFileSync(path.join(REPO_ROOT, "README.md"), "utf8");
    expect(readme).toContain("job_schema_version");
    expect(readme).toContain("2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045");
    const verifierHash = run("sha256sum", [path.join(REPO_ROOT, "scripts", "dr-backup-verify.py")]).stdout.trim().split(/\s+/)[0];
    expect(verifierHash).toBe("2fcead1083bf0a87373e9cba69bf0008cfefc33b985d94f52221b4c220f96045");
  });

  test("documents private-checkout schema reading and non-mutating native verification", () => {
    const doc = fs.readFileSync(path.join(REPO_ROOT, "docs", "production-deployment.md"), "utf8");
    expect(doc).toContain("### Private reviewed-checkout Jobs schema reader");
    expect(doc).toContain("python3 -I -");
    expect(doc).toContain("A new application release is not required");
    expect(doc).toContain("getent passwd UID");
    expect(doc).toContain('runuser --user "$owner_account"');
    expect(doc).toContain("jobs_schema_owner_uid_fixture.py");
    expect(doc).toContain("Native Arch Linux distinct-UID fixture acceptance (2026-12-28, operator-confirmed)");
    expect(doc).toContain("Ran 1 test in 0.383s");
    expect(doc).toContain("runuser: user #65534 does not exist");
    expect(doc).toContain("production credential rotation has not passed and is not claimed");
    expect(doc).toContain('upgrade --dry-run --release "$RELEASE"');
    expect(doc).toContain('rollback --dry-run --release "$RELEASE"');
    expect(doc).toContain("--rotate-jobs-credential --jobs-credential-file /root/moto-jobs-next.phc");
    expect(doc).toContain("Do not remove `--dry-run` as part of verification");
    expect(doc).toContain('test "$API_STARTED_BEFORE" = "$API_STARTED_AFTER"');
  });

  test("rejects unsafe Jobs state directory and database before any release mutation", () => {
    const fx = makeJobsGuardFixture("unsafe");
    const beforeCurrent = fs.readlinkSync(path.join(fx.deployRoot, "current"));
    const beforeDb = fs.readFileSync(fx.jobsDb);
    const beforeLog = fakeLog(fx.root);
    fs.chmodSync(fx.jobsDb, 0o640);
    const refused = fx.rollback();
    expect(refused.code).not.toBe(0);
    expect(refused.stderr).toContain("owner-only mode 0600");
    expect(fs.readlinkSync(path.join(fx.deployRoot, "current"))).toBe(beforeCurrent);
    expect(fakeLog(fx.root).slice(beforeLog.length)).toBe("");
    fs.chmodSync(fx.jobsDb, 0o600);
    expect(fs.readFileSync(fx.jobsDb)).toEqual(beforeDb);

    fs.chmodSync(fx.jobsStateDir, 0o750);
    const refusedDir = fx.rollback();
    expect(refusedDir.code).not.toBe(0);
    expect(refusedDir.stderr).toContain("owner-only mode 0700");
    fs.chmodSync(fx.jobsStateDir, 0o700);
  }, 40000);
});

describe("Jobs explicit activation, disablement, credential rotation, and sanitized verification", () => {
  const TEST_JOB_PHC =
    "$argon2id$v=19$m=65536,t=3,p=1$c2FsdHNhbHRzYWx0c2FsdA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
  const TEST_JOB_PHC_2 =
    "$argon2id$v=19$m=65536,t=3,p=1$c2FsdHNhbHRzYWx0c2FsdB$BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";
  const JOBS_ORIGIN = "https://jobs.tailnet.ts.net";
  const JOBS_UNIT = "moto-dev-center-api.service";

  function makeJobsConfigureFixture(label: string) {
    const root = makeTemp(`jobs-config-${label}-root`);
    const artifact = makeTemp(`jobs-config-${label}-artifact`);
    const admin = makeFakeAdmin(root);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, "1.0.0", `jc${label}1`, false).code).toBe(0);
    const humanUser = run("id", ["-un"]).stdout.trim();
    const jobsStateDir = path.join(root, "var-lib-jobs");
    const credentialFile = path.join(root, "jobs-credential.phc");
    const worktreeRoot = path.join(root, "moto-dev-center-worktrees");
    fs.writeFileSync(credentialFile, `${TEST_JOB_PHC}\n`);
    fs.chmodSync(credentialFile, 0o600);
    fs.mkdirSync(worktreeRoot, { recursive: true });
    const env = admin.env(root, {
      MOTO_SERVICE_USER_API: humanUser,
      MOTO_DEPLOY_JOBS_STATE_DIR: jobsStateDir,
      MOTO_DEPLOY_JOBS_HEALTH_ATTEMPTS: "1",
      MOTO_DEPLOY_JOBS_HEALTH_INTERVAL_SECS: "0",
      MOTO_DEPLOY_JOBS_HEALTH_TIMEOUT_SECS: "1",
      MOTO_DEPLOY_ROLLBACK_HEALTH_ATTEMPTS: "1",
      MOTO_DEPLOY_ROLLBACK_HEALTH_INTERVAL_SECS: "0",
      MOTO_DEPLOY_ROLLBACK_HEALTH_TIMEOUT_SECS: "1",
    });
    const install = runScript(
      "deploy-production.sh",
      ["install", "--source-root", path.join(artifact, "opt"), "--release", `1.0.0-jc${label}1`, "--no-start"],
      env
    );
    expect(install.code, `${install.stdout}\n${install.stderr}`).toBe(0);
    const envDir = env.MOTO_DEPLOY_ETC_DIR;
    const unitDir = env.MOTO_DEPLOY_SYSTEMD_DIR;
    const stateRoot = path.join(root, "systemctl-state");
    fs.mkdirSync(stateRoot, { recursive: true });
    fs.writeFileSync(path.join(stateRoot, `${JOBS_UNIT}.enabled`), "enabled\n");
    fs.writeFileSync(path.join(stateRoot, `${JOBS_UNIT}.active`), "active\n");
    const apiEnvPath = path.join(envDir, "api.env");
    const apiUnitPath = path.join(unitDir, JOBS_UNIT);
    return {
      root,
      env,
      admin,
      apiEnvPath,
      apiUnitPath,
      jobsStateDir,
      credentialFile,
      worktreeRoot,
      activateArgs: (extra: string[] = []) => [
        "configure", "--enable-jobs",
        "--jobs-trusted-origin", JOBS_ORIGIN,
        "--jobs-worktree-root", worktreeRoot,
        "--jobs-credential-file", credentialFile,
        "--accept-single-operator-tailnet-trust",
        ...extra,
      ],
      run: (args: string[], overrides: Record<string, string> = {}) =>
        runScript("deploy-production.sh", args, { ...env, ...overrides }),
    };
  }

  test("keeps Jobs disabled by default across install, upgrade, status, and verify", () => {
    const fx = makeJobsConfigureFixture("default");
    const status = fx.run(["status"]);
    expect(status.code, status.stderr).toBe(0);
    expect(status.stdout).toContain("jobs_enabled=false");
    expect(status.stdout).toContain("jobs_trusted_origin_configured=false");
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toContain("MOTO_JOBS_ENABLED=false");
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).not.toContain(TEST_JOB_PHC);
    expect(fs.readFileSync(fx.apiUnitPath, "utf8")).not.toContain("StateDirectory=moto-dev-center-jobs");
    const validation = fx.run(["validate"]);
    expect(validation.code, `${validation.stdout}\n${validation.stderr}`).toBe(0);
    expect(validation.stdout).toContain("configuration validation passed");
    expect(fs.existsSync(fx.jobsStateDir)).toBe(false);
  }, 30000);

  test("refuses unsafe activation inputs and credential files before any mutation", () => {
    const fx = makeJobsConfigureFixture("refuse");
    const beforeEnv = fs.readFileSync(fx.apiEnvPath, "utf8");
    const beforeUnit = fs.readFileSync(fx.apiUnitPath, "utf8");
    const beforeLog = fakeLog(fx.root);
    const badCases: Array<{ args: string[]; expect: string }> = [
      { args: ["configure", "--enable-jobs", "--jobs-trusted-origin", JOBS_ORIGIN, "--jobs-worktree-root", fx.worktreeRoot, "--jobs-credential-file", fx.credentialFile], expect: "requires explicit --accept-single-operator-tailnet-trust" },
      { args: ["configure", "--enable-jobs", "--jobs-trusted-origin", "http://jobs.tailnet.ts.net", "--jobs-worktree-root", fx.worktreeRoot, "--jobs-credential-file", fx.credentialFile, "--accept-single-operator-tailnet-trust"], expect: "canonical HTTPS origin" },
      { args: ["configure", "--enable-jobs", "--jobs-trusted-origin", "https://*.ts.net", "--jobs-worktree-root", fx.worktreeRoot, "--jobs-credential-file", fx.credentialFile, "--accept-single-operator-tailnet-trust"], expect: "canonical HTTPS origin" },
      { args: ["configure", "--enable-jobs", "--jobs-trusted-origin", JOBS_ORIGIN, "--jobs-worktree-root", fx.worktreeRoot, "--jobs-credential-file", fx.credentialFile, "--accept-single-operator-tailnet-trust", "--enable-tasks"], expect: "cannot combine job configuration" },
    ];
    for (const bad of badCases) {
      const result = fx.run(bad.args);
      expect(result.code, `${result.stdout}\n${result.stderr}`).not.toBe(0);
      expect(result.stderr).toContain(bad.expect);
    }
    const plaintext = path.join(fx.root, "plaintext.phc");
    fs.writeFileSync(plaintext, "super-secret-plaintext\n");
    fs.chmodSync(plaintext, 0o600);
    const badPhc = fx.run(fx.activateArgs(["--jobs-credential-file", plaintext]));
    expect(badPhc.code).not.toBe(0);
    expect(badPhc.stderr).toContain("valid bounded Argon2id PHC hash");
    expect(badPhc.stdout + badPhc.stderr).not.toContain("super-secret-plaintext");

    const overBudget = path.join(fx.root, "over-budget.phc");
    fs.writeFileSync(overBudget, "$argon2id$v=19$m=262145,t=3,p=1$c2FsdHNhbHRzYWx0c2FsdA$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n");
    fs.chmodSync(overBudget, 0o600);
    expect(fx.run(fx.activateArgs(["--jobs-credential-file", overBudget])).code).not.toBe(0);

    fs.chmodSync(fx.credentialFile, 0o644);
    const loose = fx.run(fx.activateArgs());
    expect(loose.code).not.toBe(0);
    expect(loose.stderr).toContain("owner-only mode 0600");
    fs.chmodSync(fx.credentialFile, 0o600);

    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toBe(beforeEnv);
    expect(fs.readFileSync(fx.apiUnitPath, "utf8")).toBe(beforeUnit);
    expect(fakeLog(fx.root).slice(beforeLog.length)).toBe("");
    expect(fs.existsSync(fx.jobsStateDir)).toBe(false);
  }, 30000);

  test("activates, verifies, rotates credentials, disables, and rolls back failed activation transactionally", () => {
    const fx = makeJobsConfigureFixture("lifecycle");
    const beforeEnv = fs.readFileSync(fx.apiEnvPath, "utf8");
    const beforeUnit = fs.readFileSync(fx.apiUnitPath, "utf8");

    const dryRun = fx.run(fx.activateArgs(["--dry-run"]));
    expect(dryRun.code, dryRun.stderr).toBe(0);
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toBe(beforeEnv);
    expect(fs.existsSync(fx.jobsStateDir)).toBe(false);

    const activate = fx.run(fx.activateArgs());
    expect(activate.code, `${activate.stdout}\n${activate.stderr}`).toBe(0);
    expect(activate.stdout + activate.stderr).not.toContain(TEST_JOB_PHC);
    expect(fs.statSync(fx.jobsStateDir).mode & 0o777).toBe(0o700);
    expect(fs.statSync(fx.jobsStateDir).uid).toBe(fs.statSync(fx.apiEnvPath).uid);
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toContain("MOTO_JOBS_ENABLED=true");
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toContain(TEST_JOB_PHC);
    expect(fs.readFileSync(fx.apiUnitPath, "utf8")).toContain("StateDirectory=moto-dev-center-jobs");
    expect(fs.readFileSync(fx.apiUnitPath, "utf8")).toContain("StateDirectoryMode=0700");
    const status = fx.run(["status"]);
    expect(status.stdout).toContain("jobs_enabled=true");
    expect(status.stdout).toContain("jobs_trusted_origin_configured=true");
    expect(status.stdout).not.toContain(TEST_JOB_PHC);
    expect(fx.run(["validate"]).code, "configuration validation with jobs enabled").toBe(0);

    // Seed a real Jobs database and check preservation across failed activation and disablement.
    const jobsDb = createSqliteFixture(path.join(fx.jobsStateDir, "jobs.sqlite3"), 1);
    fs.chmodSync(jobsDb, 0o600);
    const dbBytes = fs.readFileSync(jobsDb);
    const enabledEnv = fs.readFileSync(fx.apiEnvPath, "utf8");

    const failedRestart = fx.run(["configure", "--disable-jobs"], { FAKE_SYSTEMCTL_RESTART_FAIL: "1" });
    expect(failedRestart.code).not.toBe(0);
    expect(failedRestart.stderr).toContain("rolled back API changes");
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toBe(enabledEnv);
    expect(fs.readFileSync(jobsDb)).toEqual(dbBytes);

    const failedHealth = fx.run(["configure", "--disable-jobs"], { FAKE_CURL_HEALTH_FAIL: "1" });
    expect(failedHealth.code).not.toBe(0);
    expect(failedHealth.stderr).toContain("rolled back API changes");
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toBe(enabledEnv);

    // Rotation replaces only the managed PHC key without exposing secrets.
    const phc2 = path.join(fx.root, "jobs-credential-2.phc");
    fs.writeFileSync(phc2, `${TEST_JOB_PHC_2}\n`);
    fs.chmodSync(phc2, 0o600);
    const beforeRotateLog = fakeLog(fx.root);
    const rotate = fx.run(["configure", "--rotate-jobs-credential", "--jobs-credential-file", phc2]);
    expect(rotate.code, `${rotate.stdout}\n${rotate.stderr}`).toBe(0);
    const rotatedEnv = fs.readFileSync(fx.apiEnvPath, "utf8");
    expect(rotatedEnv).toContain(TEST_JOB_PHC_2);
    expect(rotatedEnv).not.toContain(TEST_JOB_PHC);
    expect(rotate.stdout + rotate.stderr).not.toContain(TEST_JOB_PHC);
    expect(rotate.stdout + rotate.stderr).not.toContain(TEST_JOB_PHC_2);
    const rotateLog = fakeLog(fx.root).slice(beforeRotateLog.length);
    expect(rotateLog).not.toContain(TEST_JOB_PHC);
    expect(rotateLog).not.toContain(TEST_JOB_PHC_2);
    expect(rotateLog).toContain(`systemctl restart ${JOBS_UNIT}`);
    expect(rotateLog.match(/systemctl restart /g)?.length).toBe(1);
    expect(rotateLog).not.toContain("restart moto-dev-center-collector.service");
    expect(fs.readFileSync(jobsDb)).toEqual(dbBytes);

    const disable = fx.run(["configure", "--disable-jobs"]);
    expect(disable.code, `${disable.stdout}\n${disable.stderr}`).toBe(0);
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).not.toContain(TEST_JOB_PHC_2);
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toContain("MOTO_JOBS_ENABLED=false");
    expect(fs.readFileSync(fx.apiUnitPath, "utf8")).not.toContain("StateDirectory=moto-dev-center-jobs");
    expect(fs.readFileSync(jobsDb)).toEqual(dbBytes);
    expect(fs.readFileSync(phc2, "utf8")).toContain(TEST_JOB_PHC_2);
    expect(fx.run(["status"]).stdout).toContain("jobs_enabled=false");
    expect(fx.run(["validate"]).code).toBe(0);
  }, 40000);

  test("rolls back failed job enablement on restart or health verification failure", () => {
    const fx = makeJobsConfigureFixture("failed-enable");
    const beforeEnv = fs.readFileSync(fx.apiEnvPath, "utf8");
    const beforeUnit = fs.readFileSync(fx.apiUnitPath, "utf8");
    const restartFail = fx.run(fx.activateArgs(), { FAKE_SYSTEMCTL_RESTART_FAIL: "1" });
    expect(restartFail.code).not.toBe(0);
    expect(restartFail.stderr).toContain("rolled back API changes");
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toBe(beforeEnv);
    expect(fs.readFileSync(fx.apiUnitPath, "utf8")).toBe(beforeUnit);
    expect(fs.existsSync(fx.jobsStateDir)).toBe(false);

    const healthFail = fx.run(fx.activateArgs(), { FAKE_CURL_HEALTH_FAIL: "1" });
    expect(healthFail.code).not.toBe(0);
    expect(healthFail.stderr).toContain("rolled back API changes");
    expect(fs.readFileSync(fx.apiEnvPath, "utf8")).toBe(beforeEnv);
    expect(fs.readFileSync(fx.apiUnitPath, "utf8")).toBe(beforeUnit);
    expect(fs.existsSync(fx.jobsStateDir)).toBe(false);
  }, 30000);

  test("verify fails closed on unsafe Jobs state directory without reading database contents", () => {
    const fx = makeJobsConfigureFixture("unsafe-verify");
    expect(fx.run(fx.activateArgs(["--no-start"])).code, "activate").toBe(0);
    const jobsDb = createSqliteFixture(path.join(fx.jobsStateDir, "jobs.sqlite3"), 1);
    fs.writeFileSync(jobsDb, "SENSITIVE_JOB_INSTRUCTION_MARKER");
    fs.chmodSync(jobsDb, 0o640);
    const validation = fx.run(["validate"]);
    expect(validation.code).not.toBe(0);
    expect(validation.stderr).toContain("owner-only mode 0600");
    expect(validation.stdout + validation.stderr).not.toContain("SENSITIVE_JOB_INSTRUCTION_MARKER");
  }, 30000);
});

describe("inactive release staging", () => {
  function makeStagingArtifact(label: string, version = "3.0.0", commit = "stg333") {
    const artifact = makeTemp(`stage-${label}-artifact`);
    makeStaticDir(artifact);
    expect(packageRelease(artifact, version, commit).code).toBe(0);
    return {
      artifact,
      sourceRoot: path.join(artifact, "opt"),
      releaseName: `${version}-${commit}`,
    };
  }

  function makeProductionState(root: string) {
    const env = testEnv(root);
    const deployRoot = env.MOTO_DEPLOY_ROOT;
    const oldRelease = path.join(deployRoot, "releases", "old-0.9.0");
    fs.mkdirSync(oldRelease, { recursive: true });
    fs.writeFileSync(path.join(oldRelease, "sentinel"), "retained-old-release\n");
    fs.symlinkSync("releases/old-0.9.0", path.join(deployRoot, "current"));
    fs.mkdirSync(env.MOTO_DEPLOY_ETC_DIR, { recursive: true });
    fs.writeFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"), "MOTO_TASKS_ENABLED=false\n");
    fs.writeFileSync(path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"), "MOTO_DOCKER_ENABLED=false\n");
    fs.mkdirSync(env.MOTO_DEPLOY_SYSTEMD_DIR, { recursive: true });
    fs.writeFileSync(
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-api.service"),
      "[Service]\nExecStart=/opt/moto-dev-center/current/bin/moto-dev-center-api\n"
    );
    const credentialsDir = path.join(root, "credentials");
    fs.mkdirSync(credentialsDir, { recursive: true });
    const credentialFile = path.join(credentialsDir, "opencode-api-key");
    fs.writeFileSync(credentialFile, "synthetic-stage-credential-not-real\n");
    const taskDb = path.join(root, "tasks-state", "tasks.sqlite3");
    const aiDb = path.join(root, "ai-state", "usage.sqlite3");
    fs.mkdirSync(path.dirname(taskDb), { recursive: true });
    fs.mkdirSync(path.dirname(aiDb), { recursive: true });
    fs.writeFileSync(taskDb, "synthetic-task-db-bytes\n");
    fs.writeFileSync(aiDb, "synthetic-ai-db-bytes\n");
    const trackedFiles = [
      path.join(env.MOTO_DEPLOY_ETC_DIR, "api.env"),
      path.join(env.MOTO_DEPLOY_ETC_DIR, "collector.env"),
      path.join(env.MOTO_DEPLOY_SYSTEMD_DIR, "moto-dev-center-api.service"),
      credentialFile,
      taskDb,
      aiDb,
      path.join(oldRelease, "sentinel"),
    ];
    const snapshot = () => ({
      current: fs.readlinkSync(path.join(deployRoot, "current")),
      files: Object.fromEntries(
        trackedFiles.map((file) => [file, fs.readFileSync(file).toString("base64")])
      ),
      etcEntries: fs.readdirSync(env.MOTO_DEPLOY_ETC_DIR).sort(),
      systemdEntries: fs.readdirSync(env.MOTO_DEPLOY_SYSTEMD_DIR).sort(),
      credentialEntries: fs.readdirSync(credentialsDir).sort(),
      oldReleaseEntries: fs.readdirSync(oldRelease).sort(),
    });
    return {
      env,
      deployRoot,
      oldRelease,
      trackedFiles,
      credentialFile,
      taskDb,
      aiDb,
      snapshot,
    };
  }

  function stageArgs(sourceRoot: string, releaseName: string, extra: string[] = []) {
    return ["stage", "--source-root", sourceRoot, "--release", releaseName, ...extra];
  }

  function stagingEntries(deployRoot: string) {
    const releasesDir = path.join(deployRoot, "releases");
    if (!fs.existsSync(releasesDir)) return [];
    return fs
      .readdirSync(releasesDir)
      .filter((name) => name.startsWith(".staging."));
  }

  test("successful staging publishes an inactive release and preserves production state", () => {
    const root = makeTemp("stage-success-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("success");
    const env = admin.env(root);
    const before = state.snapshot();
    const result = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      env
    );
    expect(result.code, `${result.stdout}\n${result.stderr}`).toBe(0);
    expect(result.stdout).toContain("inactive release staged");
    expect(result.stdout).toContain("not activated");
    expect(result.stdout).not.toContain("systemctl");
    const dest = path.join(state.deployRoot, "releases", artifact.releaseName);
    expect(fs.existsSync(path.join(dest, "release.json"))).toBe(true);
    expect(fs.existsSync(path.join(dest, "SHA256SUMS"))).toBe(true);
    expect(fs.existsSync(path.join(dest, "bin", "moto-dev-center-api"))).toBe(true);
    const checksum = Bun.spawnSync(["sha256sum", "-c", "--status", "SHA256SUMS"], { cwd: dest });
    expect(checksum.exitCode).toBe(0);
    expect(fs.statSync(path.join(dest, "release.json")).mode & 0o022).toBe(0);
    expect(fs.statSync(path.join(dest, "bin", "moto-dev-center-api")).mode & 0o111).not.toBe(0);
    expect(state.snapshot()).toEqual(before);
    expect(fs.readlinkSync(path.join(state.deployRoot, "current"))).toBe(
      "releases/old-0.9.0"
    );
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    const log = fakeLog(root);
    expect(log).not.toMatch(/systemctl|groupadd|useradd|usermod|groupdel|userdel/);
  }, 30000);

  test("checksum failure refuses publication and leaves no staging artifacts", () => {
    const root = makeTemp("stage-checksum-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("checksum");
    const releaseDir = path.join(artifact.sourceRoot, "releases", artifact.releaseName);
    fs.appendFileSync(path.join(releaseDir, "release.json"), "\n");
    const env = admin.env(root);
    const before = state.snapshot();
    const beforeLog = fakeLog(root);
    const result = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      env
    );
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("checksum verification failed");
    expect(fs.existsSync(path.join(state.deployRoot, "releases", artifact.releaseName))).toBe(false);
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);
    expect(fakeLog(root).slice(beforeLog.length)).not.toMatch(/systemctl/);
  }, 30000);

  test("rejects invalid manifest metadata before publication", () => {
    const root = makeTemp("stage-manifest-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("manifest");
    const releaseDir = path.join(artifact.sourceRoot, "releases", artifact.releaseName);
    rewriteReleaseManifest(releaseDir, (manifest) => {
      manifest.name = "not-moto-dev-center";
    });
    const env = admin.env(root);
    const before = state.snapshot();
    const result = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      env
    );
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("release manifest name must be moto-dev-center");
    expect(fs.existsSync(path.join(state.deployRoot, "releases", artifact.releaseName))).toBe(false);
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);
  }, 30000);

  test("validates job_schema_version strictly while accepting legacy releases without it", () => {
    const variants: Array<{ label: string; value: unknown; expectError?: string }> = [
      { label: "quoted", value: "1", expectError: "job_schema_version must be a single positive integer" },
      { label: "zero", value: 0, expectError: "job_schema_version must be a single positive integer" },
      { label: "negative", value: -1, expectError: "job_schema_version must be a single positive integer" },
      { label: "non-numeric", value: "v1", expectError: "job_schema_version must be a single positive integer" },
      { label: "boolean", value: true, expectError: "job_schema_version must be a single positive integer" },
      { label: "legacy", value: undefined },
    ];
    for (const variant of variants) {
      const root = makeTemp(`stage-jobs-${variant.label}-root`);
      const admin = makeFakeAdmin(root);
      const state = makeProductionState(root);
      const artifact = makeStagingArtifact(`jobs-${variant.label}`);
      const releaseDir = path.join(artifact.sourceRoot, "releases", artifact.releaseName);
      rewriteReleaseManifest(releaseDir, (manifest) => {
        delete manifest.job_schema_existing_min_version;
        delete manifest.job_schema_startup_migration_target;
        if (variant.value === undefined) {
          delete manifest.job_schema_version;
        } else {
          manifest.job_schema_version = variant.value;
        }
      });
      const env = admin.env(root);
      const before = state.snapshot();
      const result = runScript(
        "deploy-production.sh",
        stageArgs(artifact.sourceRoot, artifact.releaseName),
        env
      );
      if (variant.expectError) {
        expect(result.code, `${variant.label}: ${result.stdout}\n${result.stderr}`).not.toBe(0);
        expect(result.stderr).toContain(variant.expectError);
        expect(fs.existsSync(path.join(state.deployRoot, "releases", artifact.releaseName))).toBe(false);
        expect(stagingEntries(state.deployRoot)).toEqual([]);
        expect(state.snapshot()).toEqual(before);
      } else {
        expect(result.code, `${variant.label}: ${result.stdout}\n${result.stderr}`).toBe(0);
        expect(fs.existsSync(path.join(state.deployRoot, "releases", artifact.releaseName))).toBe(true);
      }
    }

    const root = makeTemp("stage-jobs-duplicate-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("jobs-duplicate");
    const releaseDir = path.join(artifact.sourceRoot, "releases", artifact.releaseName);
    rewriteReleaseManifest(releaseDir, (manifest) => {
      delete manifest.job_schema_existing_min_version;
      delete manifest.job_schema_startup_migration_target;
    });
    const manifestPath = path.join(releaseDir, "release.json");
    const manifestText = fs.readFileSync(manifestPath, "utf8").trimEnd();
    fs.writeFileSync(
      manifestPath,
      `${manifestText.slice(0, -1)},\n  "job_schema_version": 2\n}\n`
    );
    const rehash = run("bash", [
      "-c",
      `cd "$1" && { find bin share -type f -print0; printf 'release.json\\0'; if [[ -f README.md ]]; then printf 'README.md\\0'; fi; } | sort -z | xargs -0 sha256sum > SHA256SUMS`,
      "bash",
      releaseDir,
    ]);
    expect(rehash.code).toBe(0);
    const duplicate = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      admin.env(root)
    );
    expect(duplicate.code).not.toBe(0);
    expect(duplicate.stderr).toContain("duplicate job_schema_version");
    expect(stagingEntries(state.deployRoot)).toEqual([]);
  }, 40000);

  test("refuses an existing destination release without modifying it", () => {
    const root = makeTemp("stage-existing-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("existing");
    const dest = path.join(state.deployRoot, "releases", artifact.releaseName);
    fs.mkdirSync(dest, { recursive: true });
    fs.writeFileSync(path.join(dest, "sentinel"), "already-retained\n");
    const env = admin.env(root);
    const before = state.snapshot();
    const result = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      env
    );
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("refusing to overwrite existing release");
    expect(fs.readFileSync(path.join(dest, "sentinel"), "utf8")).toBe("already-retained\n");
    expect(fs.existsSync(path.join(dest, "release.json"))).toBe(false);
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);
  }, 30000);

  test("rejects unsafe release names, source symlinks, and path escapes before mutation", () => {
    const root = makeTemp("stage-unsafe-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("unsafe");
    const env = admin.env(root);
    const before = state.snapshot();
    const outside = makeTemp("stage-outside");
    fs.mkdirSync(outside, { recursive: true });
    fs.writeFileSync(path.join(outside, "outside.txt"), "must-not-copy");

    const traversal = runScript(
      "deploy-production.sh",
      ["stage", "--source-root", artifact.sourceRoot, "--release", "../escape"],
      env
    );
    expect(traversal.code).not.toBe(0);
    expect(traversal.stderr).toContain("invalid release name");

    const sourceRelease = path.join(artifact.sourceRoot, "releases", artifact.releaseName);
    fs.symlinkSync(outside, path.join(sourceRelease, "share", "web", "escape-link"));
    const symlink = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      env
    );
    expect(symlink.code).not.toBe(0);
    expect(symlink.stderr).toContain("must not contain symlinks");
    expect(fs.existsSync(path.join(state.deployRoot, "releases", artifact.releaseName))).toBe(false);
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);

    // Source release directory itself as a symlink escaping releases/ is rejected.
    const artifact2 = makeStagingArtifact("unsafe-release-link");
    const externalRelease = makeTemp("stage-external-release");
    fs.cpSync(
      path.join(artifact2.sourceRoot, "releases", artifact2.releaseName),
      path.join(externalRelease, "release"),
      { recursive: true }
    );
    fs.rmSync(path.join(artifact2.sourceRoot, "releases", artifact2.releaseName), {
      recursive: true,
    });
    fs.symlinkSync(
      path.join(externalRelease, "release"),
      path.join(artifact2.sourceRoot, "releases", artifact2.releaseName)
    );
    const symlinkedRelease = runScript(
      "deploy-production.sh",
      stageArgs(artifact2.sourceRoot, artifact2.releaseName),
      env
    );
    expect(symlinkedRelease.code).not.toBe(0);
    expect(symlinkedRelease.stderr).toContain("source release not found or symlinked");
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);
  }, 30000);

  test("concurrent staging attempts publish at most once without overwriting", async () => {
    const root = makeTemp("stage-concurrent-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("concurrent");
    const env = admin.env(root);
    const before = state.snapshot();
    const cleanEnv = Object.fromEntries(
      Object.entries(process.env).filter(([key]) => !key.startsWith("MOTO_"))
    );
    const spawnStage = () =>
      Bun.spawn(
        [
          "bash",
          path.join(SCRIPTS, "deploy-production.sh"),
          ...stageArgs(artifact.sourceRoot, artifact.releaseName),
        ],
        {
          cwd: REPO_ROOT,
          env: { ...cleanEnv, ...env },
          stdout: "pipe",
          stderr: "pipe",
        }
      );
    const [first, second] = await Promise.all([spawnStage(), spawnStage()]);
    const codes = await Promise.all([first.exited, second.exited]);
    await Promise.all([first.stdout.text(), first.stderr.text(), second.stdout.text(), second.stderr.text()]);
    expect(codes.filter((code) => code === 0).length).toBe(1);
    expect(codes.filter((code) => code !== 0).length).toBe(1);
    const dest = path.join(state.deployRoot, "releases", artifact.releaseName);
    const checksum = Bun.spawnSync(["sha256sum", "-c", "--status", "SHA256SUMS"], { cwd: dest });
    expect(checksum.exitCode).toBe(0);
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);
  }, 30000);

  test("a skipped no-clobber move is not reported as success and never removes another transaction's release", () => {
    const root = makeTemp("stage-skipped-move-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("skipped-move");
    const env = admin.env(root);
    const dest = path.join(state.deployRoot, "releases", artifact.releaseName);
    const before = state.snapshot();
    const fakeMv = path.join(root, "fake-admin-bin", "mv");
    fs.writeFileSync(
      fakeMv,
      `#!/usr/bin/env bash
set -euo pipefail
mkdir -p "${dest}"
printf 'other-transaction-release\\n' > "${dest}/other-release"
exit 0
`
    );
    fs.chmodSync(fakeMv, 0o755);
    const result = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      env
    );
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("concurrent staging attempt refused");
    expect(result.stdout).not.toContain("inactive release staged");
    expect(fs.readFileSync(path.join(dest, "other-release"), "utf8")).toBe(
      "other-transaction-release\n"
    );
    expect(fs.existsSync(path.join(dest, "release.json"))).toBe(false);
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);
  }, 30000);

  test("failed publish cleanup removes only transaction staging artifacts", () => {
    const root = makeTemp("stage-cleanup-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("cleanup");
    const env = admin.env(root);
    const before = state.snapshot();
    const fakeMv = path.join(root, "fake-admin-bin", "mv");
    fs.writeFileSync(fakeMv, "#!/usr/bin/env bash\nexit 1\n");
    fs.chmodSync(fakeMv, 0o755);
    let result = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      env
    );
    expect(result.code).not.toBe(0);
    expect(result.stderr).toContain("failed to atomically publish");
    expect(fs.existsSync(path.join(state.deployRoot, "releases", artifact.releaseName))).toBe(false);
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);
    fs.rmSync(fakeMv);

    // Fresh deployment root directories created by a failed stage transaction are cleaned too.
    const freshRoot = makeTemp("stage-cleanup-fresh");
    const freshAdmin = makeFakeAdmin(freshRoot);
    const freshEnv = freshAdmin.env(freshRoot);
    fs.writeFileSync(path.join(freshRoot, "fake-admin-bin", "mv"), "#!/usr/bin/env bash\nexit 1\n");
    fs.chmodSync(path.join(freshRoot, "fake-admin-bin", "mv"), 0o755);
    const freshResult = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName),
      freshEnv
    );
    expect(freshResult.code).not.toBe(0);
    expect(fs.existsSync(freshEnv.MOTO_DEPLOY_ROOT)).toBe(false);
    expect(fs.existsSync(path.join(freshRoot, "opt"))).toBe(false);
  }, 30000);

  test("dry-run is non-mutating and actual staging requires root outside test mode", () => {
    const root = makeTemp("stage-dry-root");
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("dry");
    const dryEnv = {
      ...Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith("MOTO_"))),
      ...state.env,
    };
    const before = state.snapshot();
    const releasesBefore = fs.readdirSync(path.join(state.deployRoot, "releases")).sort();
    const dryRun = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName, ["--dry-run"]),
      dryEnv
    );
    expect(dryRun.code, `${dryRun.stdout}\n${dryRun.stderr}`).toBe(0);
    expect(dryRun.stdout).toContain("[dry-run]");
    expect(dryRun.stdout).toContain("atomically publish inactive release");
    expect(fs.readdirSync(path.join(state.deployRoot, "releases")).sort()).toEqual(releasesBefore);
    expect(stagingEntries(state.deployRoot)).toEqual([]);
    expect(state.snapshot()).toEqual(before);
    expect(fs.existsSync(path.join(state.deployRoot, "releases", artifact.releaseName))).toBe(false);

    if ((process.getuid?.() ?? 0) !== 0) {
      const admin = makeFakeAdmin(root);
      const nonRootEnv = { ...admin.env(root) };
      delete nonRootEnv.MOTO_DEPLOY_TEST_NONROOT_ROOT;
      const refused = runScript(
        "deploy-production.sh",
        stageArgs(artifact.sourceRoot, artifact.releaseName),
        nonRootEnv
      );
      expect(refused.code).not.toBe(0);
      expect(refused.stderr).toContain("requires root");
      expect(fs.existsSync(path.join(state.deployRoot, "releases", artifact.releaseName))).toBe(false);
      expect(state.snapshot()).toEqual(before);
    }
  }, 30000);
  test("root stage dry-run validates private packaged artifacts under the invoking unprivileged user", () => {
    const root = makeTemp("stage-compat-root");
    const admin = makeFakeAdmin(root);
    const state = makeProductionState(root);
    const artifact = makeStagingArtifact("compat-root");
    const compatBin = path.join(root, "compat-root-bin");
    const compatLog = path.join(root, "compat-root.log");
    fs.mkdirSync(compatBin, { recursive: true });
    const currentUser = run("id", ["-un"]).stdout.trim() || os.userInfo().username;
    const currentUid = process.getuid?.() ?? 0;
    const currentGid = process.getgid?.() ?? 0;
    const write = (name: string, body: string) => {
      const file = path.join(compatBin, name);
      fs.writeFileSync(file, body);
      fs.chmodSync(file, 0o755);
    };
    write(
      "id",
      `#!/usr/bin/env bash
set -euo pipefail
if [[ "\${1:-}" == "-u" ]]; then
  if [[ $# -eq 1 ]]; then echo 0; exit 0; fi
  target="\${@: -1}"
  case "$target" in
    root) echo 0 ;;
    nobody) echo 65534 ;;
    "${currentUser}") echo ${currentUid} ;;
    *) exec /usr/bin/id "$@" ;;
  esac
  exit 0
fi
exec /usr/bin/id "$@"
`
    );
    write(
      "runuser",
      `#!/usr/bin/env bash
set -euo pipefail
user=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    -u) user="\${2:-}"; shift 2 ;;
    --) shift; break ;;
    *) shift ;;
  esac
done
echo "runuser $user" >> "$FAKE_COMPAT_LOG"
if [[ "$user" == "nobody" || "$user" == "root" || -z "$user" ]]; then
  echo "simulated inability to run compatibility check as $user" >&2
  exit 1
fi
exec "$@"
`
    );
    const env = {
      ...admin.env(root),
      PATH: `${compatBin}:${admin.bin}:${process.env.PATH ?? ""}`,
      FAKE_COMPAT_LOG: compatLog,
      SUDO_USER: currentUser,
      SUDO_UID: String(currentUid),
      SUDO_GID: String(currentGid),
    };
    const before = state.snapshot();
    const result = runScript(
      "deploy-production.sh",
      stageArgs(artifact.sourceRoot, artifact.releaseName, ["--dry-run"]),
      env
    );
    expect(result.code, `${result.stdout}\n${result.stderr}`).toBe(0);
    expect(result.stderr).not.toContain("compatibility failure");
    expect(result.stdout).toContain("[dry-run]");
    const log = fs.readFileSync(compatLog, "utf8");
    expect(log).toContain(`runuser ${currentUser}`);
    expect(log).not.toContain("runuser nobody");
    expect(state.snapshot()).toEqual(before);
  }, 30000);

});

describe("default uninstall and retained release reinstall with all five services active", () => {
  test("uninstall -> failed reinstall rollback -> clean reinstall -> explicit Docker re-activation", () => {
    const root = makeTemp("uninstall-reinstall");
    const sourceRoot = makeTemp("uninstall-reinstall-source");
    const admin = makeFakeAdmin(root);
    makeStaticDir(sourceRoot);
    expect(packageRelease(sourceRoot, "1.0.0", "cb0be56", false).code).toBe(0);
    const release = "1.0.0-cb0be56";
    const humanUser = run("id", ["-un"]).stdout.trim();
    const primaryGroup = run("id", ["-gn"]).stdout.trim();
    const taskDir = path.join(root, "var-lib-tasks");
    const aiStateDir = path.join(root, "var-lib-ai-state");
    const aiLocalDir = path.join(root, "var-lib-ai-local");
    const credentialDir = path.join(root, "credentials");
    const credentialFile = path.join(credentialDir, "opencode-api-key");
    const backupDir = path.join(root, "var-backups");
    const codexBin = path.join(root, "codex-mock");
    fs.mkdirSync(credentialDir, { recursive: true });
    fs.chmodSync(credentialDir, 0o700);
    fs.writeFileSync(credentialFile, "test-only-synthetic-credential\n");
    fs.chmodSync(credentialFile, 0o640);
    fs.writeFileSync(codexBin, "#!/bin/sh\nexit 0\n");
    fs.chmodSync(codexBin, 0o755);
    fs.mkdirSync(aiLocalDir, { recursive: true });
    fs.chmodSync(aiLocalDir, 0o750);
    fs.writeFileSync(path.join(aiLocalDir, "local-input.marker"), "preserved");
    const taskDb = createSqliteFixture(path.join(taskDir, "tasks.sqlite3"), 1);
    const taskMarker = "TASK-FIXTURE-NON-SENSITIVE";
    expect(run("sqlite3", [taskDb, `CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT); INSERT INTO tasks VALUES ('t1', '${taskMarker}');`]).code).toBe(0);
    const aiDb = createSqliteFixture(path.join(aiStateDir, "usage.sqlite3"), 1);
    fs.mkdirSync(backupDir, { recursive: true });
    fs.writeFileSync(path.join(backupDir, "tasks-backup.marker"), "preserved-backup");

    const env = admin.env(root, {
      MOTO_HUMAN_USER: humanUser,
      MOTO_AI_USAGE_GROUP: primaryGroup,
      MOTO_AI_USAGE_LOCAL_GROUP: primaryGroup,
      MOTO_AI_USAGE_CREDENTIAL_GROUP: primaryGroup,
      MOTO_SERVICE_USER_AI_USAGE_PUBLISHER: humanUser,
      MOTO_DEPLOY_TASKS_STATE_DIR: taskDir,
      MOTO_DEPLOY_AI_USAGE_METADATA_DIR: path.join(root, "ai-runtime"),
      MOTO_DEPLOY_AI_USAGE_STATE_DIR: aiStateDir,
      MOTO_DEPLOY_AI_USAGE_LOCAL_DIR: aiLocalDir,
      MOTO_DEPLOY_AI_USAGE_CREDENTIAL_FILE: credentialFile,
      MOTO_AI_USAGE_CODEX_BIN: codexBin,
      MOTO_DEPLOY_BACKUP_DIR: backupDir,
    });
    const unitDir = env.MOTO_DEPLOY_SYSTEMD_DIR;
    const etcDir = env.MOTO_DEPLOY_ETC_DIR;
    const fiveUnits = [
      "moto-dev-center-api.service",
      "moto-dev-center-collector.service",
      "moto-dev-center-workspace-publisher.service",
      "moto-dev-center-docker-publisher.service",
      "moto-dev-center-ai-usage-publisher.service",
    ];
    const unrelatedUnit = path.join(unitDir, "unrelated.service");
    fs.mkdirSync(unitDir, { recursive: true });
    fs.writeFileSync(unrelatedUnit, "[Unit]\nDescription=unrelated\n");
    const envFiles = ["api.env", "collector.env", "publisher.env", "docker-publisher.env", "ai-usage-publisher.env"];
    const taskBytes = fs.readFileSync(taskDb);
    const aiBytes = fs.readFileSync(aiDb);
    const credentialBytes = fs.readFileSync(credentialFile);

    const install = runScript(
      "deploy-production.sh",
      ["install", "--source-root", path.join(sourceRoot, "opt"), "--release", release, "--no-start"],
      env
    );
    expect(install.code, `${install.stdout}\n${install.stderr}`).toBe(0);
    // Explicit separately approved AI usage provider activation (preserved across uninstall/reinstall).
    const enableAi = runScript(
      "deploy-production.sh",
      ["configure", "--enable-ai-usage-opencode", "--ai-usage-credential-file", credentialFile],
      env
    );
    expect(enableAi.code, `${enableAi.stdout}\n${enableAi.stderr}`).toBe(0);
    expect(run("systemctl", ["enable", "--now", ...fiveUnits], env).code).toBe(0);
    for (const unit of fiveUnits) {
      expect(fs.existsSync(path.join(unitDir, unit))).toBe(true);
      expect(run("systemctl", ["is-enabled", unit], env).stdout.trim()).toBe("enabled");
      expect(run("systemctl", ["is-active", unit], env).stdout.trim()).toBe("active");
    }

    // Non-mutating uninstall preview.
    const beforePreview = fs.readdirSync(unitDir).sort();
    const preview = runScript("deploy-production.sh", ["uninstall", "--dry-run"], env);
    expect(preview.code, `${preview.stdout}\n${preview.stderr}`).toBe(0);
    expect(preview.stdout).toContain("[dry-run]");
    expect(fs.readdirSync(unitDir).sort()).toEqual(beforePreview);

    // Exact default uninstall (no destructive optional flags).
    const uninstall = runScript("deploy-production.sh", ["uninstall"], env);
    expect(uninstall.code, `${uninstall.stdout}\n${uninstall.stderr}`).toBe(0);
    for (const unit of fiveUnits) {
      expect(fs.existsSync(path.join(unitDir, unit))).toBe(false);
      expect(run("systemctl", ["is-enabled", unit], env).stdout.trim()).toBe("disabled");
      expect(run("systemctl", ["is-active", unit], env).stdout.trim()).toBe("inactive");
    }
    expect(fs.existsSync(unrelatedUnit)).toBe(true);
    expect(fs.readFileSync(unrelatedUnit, "utf8")).toContain("unrelated");
    for (const name of envFiles) expect(fs.existsSync(path.join(etcDir, name))).toBe(true);
    expect(fs.existsSync(credentialFile)).toBe(true);
    expect(fs.readFileSync(credentialFile)).toEqual(credentialBytes);
    expect(fs.readFileSync(path.join(aiLocalDir, "local-input.marker"), "utf8")).toBe("preserved");
    expect(fs.readFileSync(taskDb)).toEqual(taskBytes);
    expect(fs.readFileSync(aiDb)).toEqual(aiBytes);
    expect(fs.readFileSync(path.join(backupDir, "tasks-backup.marker"), "utf8")).toBe("preserved-backup");
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(`releases/${release}`);
    expect(fs.readdirSync(path.join(env.MOTO_DEPLOY_ROOT, "releases"))).toEqual([release]);
    const uninstallLog = fakeLog(root);
    expect(uninstallLog).not.toMatch(/userdel|groupdel/);
    const disableLine = uninstallLog.split("\n").find((line) => line.startsWith("systemctl disable --now ")) ?? "";
    for (const unit of fiveUnits) expect(disableLine).toContain(unit);

    // Failing reinstall must roll back to POST-UNINSTALL state, not original running state.
    const failed = runScript("deploy-production.sh", ["install", "--release", release], {
      ...env,
      FAKE_SYSTEMD_ANALYZE_FAIL: "1",
    });
    expect(failed.code).not.toBe(0);
    expect(failed.stderr).toContain("installation failed; rolling back deployment changes");
    for (const unit of fiveUnits) {
      expect(fs.existsSync(path.join(unitDir, unit))).toBe(false);
      expect(run("systemctl", ["is-enabled", unit], env).stdout.trim()).toBe("disabled");
      expect(run("systemctl", ["is-active", unit], env).stdout.trim()).toBe("inactive");
    }
    expect(fs.existsSync(unrelatedUnit)).toBe(true);
    expect(fs.readFileSync(taskDb)).toEqual(taskBytes);
    expect(fs.readFileSync(aiDb)).toEqual(aiBytes);
    expect(fs.readFileSync(credentialFile)).toEqual(credentialBytes);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(`releases/${release}`);

    // Tested recovery: clean retained-release reinstall restores units and preserves state.
    const recovery = runScript("deploy-production.sh", ["install", "--release", release], env);
    expect(recovery.code, `${recovery.stdout}\n${recovery.stderr}`).toBe(0);
    expect(fs.readlinkSync(path.join(env.MOTO_DEPLOY_ROOT, "current"))).toBe(`releases/${release}`);
    for (const unit of fiveUnits) expect(fs.existsSync(path.join(unitDir, unit))).toBe(true);
    expect(run("systemctl", ["is-enabled", "moto-dev-center-docker-publisher.service"], env).stdout.trim()).toBe("disabled");
    expect(run("systemctl", ["is-active", "moto-dev-center-docker-publisher.service"], env).stdout.trim()).toBe("inactive");
    expect(run("systemctl", ["is-active", "moto-dev-center-ai-usage-publisher.service"], env).stdout.trim()).toBe("active");
    expect(fs.existsSync(unrelatedUnit)).toBe(true);
    expect(fs.readFileSync(taskDb)).toEqual(taskBytes);
    expect(fs.readFileSync(aiDb)).toEqual(aiBytes);
    expect(fs.readFileSync(credentialFile)).toEqual(credentialBytes);

    const postRecoveryValidate = runScript("deploy-production.sh", ["validate", "--release", release], env);
    expect(postRecoveryValidate.code, `${postRecoveryValidate.stdout}\n${postRecoveryValidate.stderr}`).toBe(0);

    // Separately approved Docker re-activation restores the fifth active service.
    const dockerEnable = runScript(
      "deploy-production.sh",
      ["configure", "--enable-docker-monitoring", "--accept-docker-socket-risk"],
      env
    );
    expect(dockerEnable.code, `${dockerEnable.stdout}\n${dockerEnable.stderr}`).toBe(0);
    for (const unit of fiveUnits) {
      expect(run("systemctl", ["is-enabled", unit], env).stdout.trim()).toBe("enabled");
      expect(run("systemctl", ["is-active", unit], env).stdout.trim()).toBe("active");
    }
    expect(fs.readFileSync(path.join(etcDir, "collector.env"), "utf8")).toContain("MOTO_DOCKER_ENABLED=false");
    expect(fs.readFileSync(path.join(unitDir, "moto-dev-center-collector.service"), "utf8")).toContain("moto-dev-center-docker");
    expect(fs.readFileSync(taskDb)).toEqual(taskBytes);
    expect(fs.readFileSync(aiDb)).toEqual(aiBytes);
    expect(fs.readFileSync(credentialFile)).toEqual(credentialBytes);
    expect(fs.readFileSync(path.join(backupDir, "tasks-backup.marker"), "utf8")).toBe("preserved-backup");
    expect(fs.readFileSync(aiLocalDir + "/local-input.marker", "utf8")).toBe("preserved");
  }, 30000);
});
