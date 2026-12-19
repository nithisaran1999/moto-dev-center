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
echo "systemctl $*" >> "$FAKE_LOG"
exit 0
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
    expect(log).toContain("systemctl enable --now moto-dev-center-collector.service moto-dev-center-api.service");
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
