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
  const result = Bun.spawnSync([command, ...args], {
    cwd: REPO_ROOT,
    env: { ...process.env, ...env },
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
now=0
quiet=0
units=()
for arg in "$@"; do
  case "$arg" in
    --now) now=1 ;;
    --quiet) quiet=1 ;;
    -*) ;;
    *) units+=("$arg") ;;
  esac
done
read_state() {
  local unit="$1" kind="$2" default="$3" value
  if [[ -f "$state_dir/\${unit}.\${kind}" ]]; then
    value="$(cat "$state_dir/\${unit}.\${kind}")"
  else
    value="$default"
  fi
  printf '%s' "$value"
}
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
    for unit in "\${units[@]}"; do
      printf 'enabled\n' > "$state_dir/\${unit}.enabled"
      if [[ "$now" -eq 1 ]]; then printf 'active\n' > "$state_dir/\${unit}.active"; fi
    done
    ;;
  disable)
    for unit in "\${units[@]}"; do
      printf 'disabled\n' > "$state_dir/\${unit}.enabled"
      if [[ "$now" -eq 1 ]]; then printf 'inactive\n' > "$state_dir/\${unit}.active"; fi
    done
    ;;
  start)
    for unit in "\${units[@]}"; do printf 'active\n' > "$state_dir/\${unit}.active"; done
    ;;
  stop)
    for unit in "\${units[@]}"; do printf 'inactive\n' > "$state_dir/\${unit}.active"; done
    ;;
  restart)
    if [[ "\${FAKE_SYSTEMCTL_RESTART_FAIL:-0}" == "1" ]]; then
      exit 1
    fi
    for unit in "\${units[@]}"; do printf 'active\n' > "$state_dir/\${unit}.active"; done
    ;;
  daemon-reload)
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

function packageRelease(root: string, version: string, commit: string, activate = true) {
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
    "--static-dir",
    path.join(root, "web-build"),
    "--version",
    version,
    "--git-commit",
    commit,
  ];
  if (activate) args.push("--activate");
  return runScript("package-release.sh", args);
}

afterAll(() => {
  while (tempRoots.length > 0) {
    const dir = tempRoots.pop();
    if (dir) fs.rmSync(dir, { recursive: true, force: true });
  }
});

describe("production packaging and compatibility", () => {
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
    expect(fs.existsSync(env.MOTO_DEPLOY_RUNTIME_DIR)).toBe(false);
    const log = fakeLog(root);
    expect(log).toContain("systemd-analyze verify");
    expect(log).toContain("userdel moto-dev-center-api");
    expect(log).toContain("groupdel moto-dev-center-api");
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
  });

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
  });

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
  });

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
  });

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
  });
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
rc="\${FAKE_NSENTER_PROBE_RC:-7}"
exit "$rc"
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
    expect(probeFailure.stderr).toContain("could not execute Docker socket probe");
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
