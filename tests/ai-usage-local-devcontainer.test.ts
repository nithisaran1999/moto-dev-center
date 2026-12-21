import { afterAll, describe, expect, test } from "bun:test";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";

const REPO_ROOT = path.resolve(import.meta.dir, "..");
const SCRIPTS = path.join(REPO_ROOT, "scripts");
const tempRoots: string[] = [];

function makeTemp(label: string): string {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), `moto-ai-local-${label}-`));
  tempRoots.push(dir);
  return dir;
}

function isolatedInheritedEnv(): Record<string, string | undefined> {
  return Object.fromEntries(
    Object.entries(process.env).filter(([key]) => !key.startsWith("MOTO_"))
  );
}

function cleanEnv(env: Record<string, string | undefined>): Record<string, string> {
  return Object.fromEntries(
    Object.entries(env).filter((entry): entry is [string, string] => entry[1] !== undefined)
  );
}

function run(command: string, args: string[], env: Record<string, string | undefined> = {}) {
  const result = Bun.spawnSync([command, ...args], {
    cwd: REPO_ROOT,
    env: cleanEnv({ ...isolatedInheritedEnv(), ...env }),
    stdout: "pipe",
    stderr: "pipe",
  });
  return {
    code: result.exitCode,
    stdout: result.stdout.toString(),
    stderr: result.stderr.toString(),
  };
}

function runScript(name: string, args: string[], env: Record<string, string | undefined> = {}) {
  return run("bash", [path.join(SCRIPTS, name), ...args], env);
}

function currentIdentity() {
  return {
    uid: Number(run("id", ["-u"]).stdout.trim()),
    primaryGid: Number(run("id", ["-g"]).stdout.trim()),
    groups: run("id", ["-G"])
      .stdout.trim()
      .split(/\s+/)
      .filter(Boolean)
      .map(Number),
  };
}

function writeFakeDocker(root: string): { bin: string; log: string } {
  const bin = path.join(root, "fake-docker-bin");
  const log = path.join(root, "docker.log");
  fs.mkdirSync(bin, { recursive: true });
  const script = path.join(bin, "docker");
  fs.writeFileSync(
    script,
    `#!/usr/bin/env bash
set -euo pipefail
printf '%s\\n' "$*" >> "$FAKE_DOCKER_LOG"
if [[ "\${1:-}" == "inspect" ]]; then
  echo true
  exit 0
fi
if [[ "\${1:-}" == "exec" ]]; then
  if [[ " $* " == *" test -d "* ]]; then
    exit 0
  fi
  if [[ " $* " == *"ai-usage-local-verify.sh"* ]]; then
    [[ "\${FAKE_DOCKER_VERIFY_FAIL:-0}" == "1" ]] && exit 1
    exit 0
  fi
  if [[ " $* " == *"pi-workspace.sh"* ]]; then
    exit 0
  fi
  exit 0
fi
exit 0
`
  );
  fs.chmodSync(script, 0o755);
  return { bin, log };
}

function makeInputDir(root: string, gid: number, mode = 0o750): string {
  const dir = path.join(root, "ai-usage-local");
  fs.mkdirSync(dir, { recursive: true });
  fs.chownSync(dir, -1, gid);
  fs.chmodSync(dir, mode);
  return dir;
}

function makeEventFile(dir: string, name: string, gid: number, mode = 0o640): string {
  const file = path.join(dir, name);
  fs.writeFileSync(file, '{"schema_version":1}\n');
  fs.chownSync(file, -1, gid);
  fs.chmodSync(file, mode);
  return file;
}

function launcherEnv(
  root: string,
  dir: string,
  gid: string | number | undefined,
  extra: Record<string, string | undefined> = {}
) {
  const fake = writeFakeDocker(root);
  const env: Record<string, string | undefined> = {
    ...isolatedInheritedEnv(),
    PATH: `${fake.bin}:${process.env.PATH ?? ""}`,
    FAKE_DOCKER_LOG: fake.log,
    MOTO_AI_USAGE_LOCAL_DIR: dir,
    MOTO_AI_USAGE_LOCAL_GROUP_GID: gid === undefined ? undefined : String(gid),
    ...extra,
  };
  if (gid === undefined) {
    delete env.MOTO_AI_USAGE_LOCAL_GROUP_GID;
  }
  if (dir === "") {
    delete env.MOTO_AI_USAGE_LOCAL_DIR;
  }
  return { env, log: fake.log };
}

afterAll(() => {
  for (const root of tempRoots) {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

describe("opt-in DevContainer local AI usage configuration", () => {
  test("default DevContainer remains disabled and opt-in config preserves all baseline integrations", () => {
    const baselinePath = path.join(REPO_ROOT, ".devcontainer/devcontainer.json");
    const optInPath = path.join(REPO_ROOT, ".devcontainer/ai-usage-local/devcontainer.json");
    const baselineRaw = fs.readFileSync(baselinePath, "utf8");
    const optInRaw = fs.readFileSync(optInPath, "utf8");
    const baseline = JSON.parse(baselineRaw) as Record<string, any>;
    const optIn = JSON.parse(optInRaw) as Record<string, any>;

    expect(baselineRaw).not.toContain("MOTO_AI_USAGE");
    expect(baselineRaw).not.toContain("ai-usage-local");
    expect(baselineRaw).not.toContain("--group-add");
    expect(baselineRaw).not.toContain("/var/lib/moto-dev-center-ai-usage-local");

    expect(optInRaw).not.toMatch(/--group-add=[0-9]+/);
    expect(optInRaw).toContain("${localEnv:MOTO_AI_USAGE_LOCAL_GROUP_GID}");
    expect(optIn.name).toContain("Local AI Usage");
    expect(optIn.build.dockerfile).toBe("../Dockerfile");
    expect(optIn.build.context).toBe("..");
    expect(optIn.remoteUser).toBe(baseline.remoteUser);
    expect(optIn.updateRemoteUserUID).toBe(true);
    expect(optIn.updateRemoteUserUID).toBe(baseline.updateRemoteUserUID);
    expect(optIn.init).toBe(baseline.init);
    expect(optIn.shutdownAction).toBe(baseline.shutdownAction);
    expect(optIn.workspaceMount).toBe(baseline.workspaceMount);
    expect(optIn.workspaceFolder).toBe(baseline.workspaceFolder);
    expect(optIn.forwardPorts).toEqual(baseline.forwardPorts);
    expect(optIn.portsAttributes).toEqual(baseline.portsAttributes);
    expect(optIn.customizations).toEqual(baseline.customizations);
    expect(optIn.postCreateCommand).toBe(baseline.postCreateCommand);

    // Existing runArgs and every workspace/worktree/SSH/Pi-status mount are preserved.
    expect(optIn.runArgs).toContain("--name=dev-moto-dev-center");
    expect(optIn.runArgs).toContain("--group-add=${localEnv:MOTO_AI_USAGE_LOCAL_GROUP_GID}");
    expect(optIn.runArgs).not.toContain("--privileged");
    expect(optIn.runArgs.join(" ")).not.toContain("docker.sock");
    for (const mount of baseline.mounts as string[]) {
      expect(optIn.mounts).toContain(mount);
    }
    const newMounts = (optIn.mounts as string[]).filter(
      (mount) => !(baseline.mounts as string[]).includes(mount)
    );
    expect(newMounts).toEqual([
      "source=/var/lib/moto-dev-center-ai-usage-local,target=/var/lib/moto-dev-center-ai-usage-local,type=bind",
    ]);

    for (const mount of optIn.mounts as string[]) {
      expect(mount).not.toContain("/etc/moto-dev-center");
      expect(mount).not.toContain("opencode-api-key");
      expect(mount).not.toContain("/var/lib/moto-dev-center-ai-usage,");
      expect(mount).not.toMatch(/\/var\/lib\/moto-dev-center-ai-usage(?:,|$)/);
      expect(mount).not.toContain("/codex");
      expect(mount).not.toContain("docker.sock");
    }
    const usageMount = newMounts[0];
    expect(usageMount).not.toContain("readonly");
    expect(usageMount).not.toMatch(/,ro(?:,|$)/);

    expect(optIn.containerEnv.SSH_AUTH_SOCK).toBe(baseline.containerEnv.SSH_AUTH_SOCK);
    expect(optIn.containerEnv.MOTO_AGENT_STATUS_DIR).toBe(baseline.containerEnv.MOTO_AGENT_STATUS_DIR);
    expect(optIn.containerEnv.MOTO_AI_USAGE_DIR).toBe("/var/lib/moto-dev-center-ai-usage-local");
    expect(optIn.containerEnv.MOTO_AI_USAGE_GROUP).toBe(
      "${localEnv:MOTO_AI_USAGE_LOCAL_GROUP_GID}"
    );
    expect(optIn.initializeCommand).toContain("scripts/ai-usage-local-host-check.sh");
    expect(optIn.initializeCommand).toContain("agent-status");
  });

  test("host preflight validates configurable numeric GID, workspace owner, mode, and path safety", () => {
    const root = makeTemp("host");
    const identity = currentIdentity();
    const dir = makeInputDir(root, identity.primaryGid);
    const env = {
      MOTO_AI_USAGE_LOCAL_DIR: dir,
      MOTO_AI_USAGE_LOCAL_GROUP_GID: String(identity.primaryGid),
    };

    const ok = runScript("ai-usage-local-host-check.sh", [], env);
    expect(ok.code).toBe(0);
    expect(ok.stdout).toContain("mode 0750");
    expect(ok.stdout).toContain(`group GID ${identity.primaryGid}`);

    for (const invalidGid of ["", "abc", "0", "-5", "not-a-gid", "2147483648"]) {
      const invalid = runScript("ai-usage-local-host-check.sh", [], {
        ...env,
        MOTO_AI_USAGE_LOCAL_GROUP_GID: invalidGid,
      });
      expect(invalid.code).not.toBe(0);
      expect(invalid.stderr).toContain("MOTO_AI_USAGE_LOCAL_GROUP_GID");
    }

    const wrongGid = runScript("ai-usage-local-host-check.sh", [], {
      ...env,
      MOTO_AI_USAGE_LOCAL_GROUP_GID: String(identity.primaryGid + 1),
    });
    expect(wrongGid.code).not.toBe(0);
    expect(wrongGid.stderr).toMatch(/does not resolve to a host group|does not match MOTO_AI_USAGE_LOCAL_GROUP_GID/);

    fs.chmodSync(dir, 0o755);
    const wrongMode = runScript("ai-usage-local-host-check.sh", [], env);
    expect(wrongMode.code).not.toBe(0);
    expect(wrongMode.stderr).toContain("mode 0750");
    fs.chmodSync(dir, 0o750);

    const link = path.join(root, "ai-usage-link");
    fs.symlinkSync(dir, link);
    const symlink = runScript("ai-usage-local-host-check.sh", [], {
      ...env,
      MOTO_AI_USAGE_LOCAL_DIR: link,
    });
    expect(symlink.code).not.toBe(0);
    expect(symlink.stderr).toContain("symlink");
  });

  test("container verifier checks effective UID/groups, mount isolation, and event permissions", () => {
    const root = makeTemp("verify");
    const identity = currentIdentity();
    const emptyMountinfo = path.join(root, "empty.mountinfo");
    fs.writeFileSync(emptyMountinfo, "");
    const dir = makeInputDir(root, identity.primaryGid);
    const baseArgs = [
      "--input-dir", dir,
      "--group", String(identity.primaryGid),
      "--expected-uid", String(identity.uid),
      "--mountinfo", emptyMountinfo,
    ];

    const empty = runScript("ai-usage-local-verify.sh", baseArgs);
    expect(empty.code).toBe(0);
    expect(empty.stdout).toContain(`uid=${identity.uid}`);
    expect(empty.stdout).toContain(`gid=${identity.primaryGid}`);
    expect(empty.stdout).toContain("events=0");

    const event = makeEventFile(dir, "usage-event-1.json", identity.primaryGid);
    const withEvent = runScript("ai-usage-local-verify.sh", baseArgs);
    expect(withEvent.code).toBe(0);
    expect(withEvent.stdout).toContain("events=1");

    fs.chmodSync(event, 0o644);
    const unsafeMode = runScript("ai-usage-local-verify.sh", baseArgs);
    expect(unsafeMode.code).not.toBe(0);
    expect(unsafeMode.stderr).toContain("mode 0640");
    fs.chmodSync(event, 0o640);

    const link = path.join(dir, "usage-link.json");
    fs.symlinkSync(event, link);
    const unsafeLink = runScript("ai-usage-local-verify.sh", baseArgs);
    expect(unsafeLink.code).not.toBe(0);
    expect(unsafeLink.stderr).toContain("non-symlink");
    fs.rmSync(link);

    const wrongGroup = runScript("ai-usage-local-verify.sh", [
      "--input-dir", dir,
      "--group", "1",
      "--expected-uid", String(identity.uid),
      "--mountinfo", emptyMountinfo,
    ]);
    expect(wrongGroup.code).not.toBe(0);
    expect(wrongGroup.stderr).toContain("supplementary groups");

    const wrongUid = runScript("ai-usage-local-verify.sh", [
      "--input-dir", dir,
      "--group", String(identity.primaryGid),
      "--expected-uid", String(identity.uid + 1),
      "--mountinfo", emptyMountinfo,
    ]);
    expect(wrongUid.code).not.toBe(0);
    expect(wrongUid.stderr).toContain("effective process UID");

    const forbiddenMountinfo = path.join(root, "forbidden.mountinfo");
    fs.writeFileSync(
      forbiddenMountinfo,
      "100 1 0:1 / /etc/moto-dev-center/credentials rw - ext4 /dev/null rw\n"
    );
    const forbidden = runScript("ai-usage-local-verify.sh", [
      "--input-dir", dir,
      "--group", String(identity.primaryGid),
      "--expected-uid", String(identity.uid),
      "--mountinfo", forbiddenMountinfo,
    ]);
    expect(forbidden.code).not.toBe(0);
    expect(forbidden.stderr).toContain("forbidden production credential/state/auth path");

    const roMountinfo = path.join(root, "ro.mountinfo");
    fs.writeFileSync(roMountinfo, `200 1 0:1 / ${dir} ro - ext4 /dev/null rw\n`);
    const readonly = runScript("ai-usage-local-verify.sh", [
      ...baseArgs,
      "--mountinfo", roMountinfo,
      "--require-mount",
    ]);
    expect(readonly.code).not.toBe(0);
    expect(readonly.stderr).toContain("read-write");

    const rwMountinfo = path.join(root, "rw.mountinfo");
    fs.writeFileSync(rwMountinfo, `200 1 0:1 / ${dir} rw - ext4 /dev/null rw\n`);
    const writable = runScript("ai-usage-local-verify.sh", [
      ...baseArgs,
      "--mountinfo", rwMountinfo,
      "--require-mount",
    ]);
    expect(writable.code).toBe(0);
  });

  test("container-pi remains unchanged by default, verifies opt-in sessions, and fails closed", () => {
    const identity = currentIdentity();
    const root = makeTemp("launcher");
    const dir = makeInputDir(root, identity.primaryGid);

    // Default/dev environment: unset opt-in GID leaves existing Pi launch untouched.
    const defaultRoot = makeTemp("launcher-default");
    const defaultLaunch = launcherEnv(defaultRoot, "", undefined);
    const defaultResult = run("bash", [path.join(SCRIPTS, "container-pi"), "--version"], defaultLaunch.env);
    expect(defaultResult.code).toBe(0);
    const defaultLog = fs.readFileSync(defaultLaunch.log, "utf8");
    expect(defaultLog).toContain("inspect -f");
    expect(defaultLog).toContain("pi-workspace.sh");
    expect(defaultLog).not.toContain("MOTO_AI_USAGE");
    expect(defaultLog).not.toContain("ai-usage-local-verify.sh");

    // Explicit opt-in: host validation + container preflight, then env passed to participating Pi.
    const optInLaunch = launcherEnv(root, dir, identity.primaryGid);
    const optInResult = run("bash", [path.join(SCRIPTS, "container-pi"), "--version"], optInLaunch.env);
    expect(optInResult.code).toBe(0);
    const optInLog = fs.readFileSync(optInLaunch.log, "utf8");
    expect(optInLog).toContain("ai-usage-local-verify.sh");
    expect(optInLog).toContain(`--expected-uid ${identity.uid}`);
    expect(optInLog).toContain(`MOTO_AI_USAGE_DIR=${dir}`);
    expect(optInLog).toContain(`MOTO_AI_USAGE_GROUP=${identity.primaryGid}`);
    const piLine = optInLog
      .split("\n")
      .find((line) => line.includes("pi-workspace.sh")) ?? "";
    expect(piLine).toContain(`-e MOTO_AI_USAGE_DIR=${dir}`);
    expect(piLine).toContain(`-e MOTO_AI_USAGE_GROUP=${identity.primaryGid}`);
    expect(piLine).toContain("-w ");
    expect(optInLog).not.toContain("/etc/moto-dev-center");
    expect(optInLog).not.toContain("opencode-api-key");
    expect(optInLog).not.toContain("docker.sock");

    const invalidGid = launcherEnv(makeTemp("launcher-invalid-gid"), dir, "not-a-gid");
    const invalidGidResult = run("bash", [path.join(SCRIPTS, "container-pi"), "--version"], invalidGid.env);
    expect(invalidGidResult.code).not.toBe(0);
    expect(invalidGidResult.stderr).toContain("MOTO_AI_USAGE_LOCAL_GROUP_GID");
    expect(fs.readFileSync(invalidGid.log, "utf8")).not.toContain("pi-workspace.sh");

    fs.chmodSync(dir, 0o755);
    const badHostMode = launcherEnv(makeTemp("launcher-host-mode"), dir, identity.primaryGid);
    const badHostModeResult = run("bash", [path.join(SCRIPTS, "container-pi"), "--version"], badHostMode.env);
    expect(badHostModeResult.code).not.toBe(0);
    expect(badHostModeResult.stderr).toContain("mode 0750");
    expect(fs.readFileSync(badHostMode.log, "utf8")).not.toContain("ai-usage-local-verify.sh");
    expect(fs.readFileSync(badHostMode.log, "utf8")).not.toContain("pi-workspace.sh");
    fs.chmodSync(dir, 0o750);

    const preflightFailure = launcherEnv(makeTemp("launcher-preflight-fail"), dir, identity.primaryGid, {
      FAKE_DOCKER_VERIFY_FAIL: "1",
    });
    const preflightFailureResult = run("bash", [path.join(SCRIPTS, "container-pi"), "--version"], preflightFailure.env);
    expect(preflightFailureResult.code).not.toBe(0);
    expect(preflightFailureResult.stderr).toContain("preflight failed");
    const preflightLog = fs.readFileSync(preflightFailure.log, "utf8");
    expect(preflightLog).toContain("ai-usage-local-verify.sh");
    expect(preflightLog).not.toContain("pi-workspace.sh");
  });

  test("Pi workspace launch verifies opt-in UID, effective groups, and event permissions before executing Pi", () => {
    const root = makeTemp("pi-workspace");
    const identity = currentIdentity();
    const inputDir = makeInputDir(root, identity.primaryGid);
    const sharedDir = path.join(root, "shared");
    const localAgentDir = path.join(root, "local-agent");
    const sessionsRoot = path.join(root, "sessions");
    const bin = path.join(root, "bin");
    const piLog = path.join(root, "pi.log");
    fs.mkdirSync(sharedDir, { recursive: true });
    fs.mkdirSync(bin, { recursive: true });
    const fakePi = path.join(bin, "pi");
    fs.writeFileSync(fakePi, `#!/usr/bin/env bash\nprintf '%s\\n' "$*" >> "$FAKE_PI_LOG"\n`);
    fs.chmodSync(fakePi, 0o755);

    const baseEnv: Record<string, string | undefined> = {
      ...isolatedInheritedEnv(),
      HOME: root,
      PATH: `${bin}:${process.env.PATH ?? ""}`,
      FAKE_PI_LOG: piLog,
      PI_SHARED_DIR: sharedDir,
      PI_LOCAL_AGENT_DIR: localAgentDir,
      PI_WORKSPACE_SESSIONS_ROOT: sessionsRoot,
      MOTO_AI_USAGE_DIR: inputDir,
      MOTO_AI_USAGE_GROUP: String(identity.primaryGid),
    };
    const ok = run("bash", [path.join(SCRIPTS, "pi-workspace.sh"), "--version"], baseEnv);
    expect(ok.code).toBe(0);
    expect(fs.readFileSync(piLog, "utf8")).toContain("--version");

    const event = makeEventFile(inputDir, "usage-event-1.json", identity.primaryGid);
    fs.chmodSync(event, 0o644);
    fs.writeFileSync(piLog, "");
    const unsafe = run("bash", [path.join(SCRIPTS, "pi-workspace.sh"), "--version"], baseEnv);
    expect(unsafe.code).not.toBe(0);
    expect(unsafe.stderr).toContain("local AI usage input verification failed");
    expect(fs.readFileSync(piLog, "utf8")).toBe("");
    fs.chmodSync(event, 0o640);

    const wrongGroup = run("bash", [path.join(SCRIPTS, "pi-workspace.sh"), "--version"], {
      ...baseEnv,
      MOTO_AI_USAGE_GROUP: "1",
    });
    expect(wrongGroup.code).not.toBe(0);
    expect(wrongGroup.stderr).toContain("supplementary groups");

    const disabledEnv = { ...baseEnv };
    delete disabledEnv.MOTO_AI_USAGE_DIR;
    delete disabledEnv.MOTO_AI_USAGE_GROUP;
    fs.writeFileSync(piLog, "");
    const disabled = run("bash", [path.join(SCRIPTS, "pi-workspace.sh"), "--version"], disabledEnv);
    expect(disabled.code).toBe(0);
    expect(fs.readFileSync(piLog, "utf8")).toContain("--version");

    // Existing owner-only development mode (dir configured without group) is not forced into group verification.
    const ownerOnlyEnv = { ...baseEnv };
    delete ownerOnlyEnv.MOTO_AI_USAGE_GROUP;
    fs.chmodSync(inputDir, 0o700);
    fs.writeFileSync(piLog, "");
    const ownerOnly = run("bash", [path.join(SCRIPTS, "pi-workspace.sh"), "--version"], ownerOnlyEnv);
    expect(ownerOnly.code).toBe(0);
    expect(fs.readFileSync(piLog, "utf8")).toContain("--version");
    fs.chmodSync(inputDir, 0o750);
  });

  test("actual workspace-verify resolves its verifier path independently of cwd and enforces opt-in local AI usage checks", async () => {
    const root = makeTemp("workspace-verify");
    const repo = path.join(root, "repo");
    const siblingRoot = path.join(root, "moto-dev-center-worktrees");
    const sharedDir = path.join(root, "shared-pi");
    const sshDir = path.join(root, "ssh-bin");
    const sshSocket = path.join(root, "ssh-agent.sock");
    const eventDir = path.join(root, "ai-usage-local");
    const fakeSshAdd = path.join(sshDir, "ssh-add");
    fs.mkdirSync(path.join(repo, ".agents", "skills"), { recursive: true });
    fs.mkdirSync(path.join(repo, ".pi", "prompts"), { recursive: true });
    fs.mkdirSync(siblingRoot, { recursive: true });
    fs.mkdirSync(sharedDir, { recursive: true });
    fs.mkdirSync(path.join(sharedDir, "prompts"), { recursive: true });
    fs.chmodSync(sharedDir, 0o555);
    fs.writeFileSync(path.join(repo, ".agents", "skills", "sample.md"), "skill\n");
    fs.writeFileSync(path.join(repo, ".pi", "prompts", "sample.md"), "prompt\n");
    fs.mkdirSync(sshDir, { recursive: true });
    fs.writeFileSync(fakeSshAdd, "#!/usr/bin/env bash\necho 'ssh-ed25519 AAAATEST smoke-test'\n");
    fs.chmodSync(fakeSshAdd, 0o755);
    const gitInit = run("git", ["init", "-q", repo]);
    expect(gitInit.code).toBe(0);
    fs.writeFileSync(path.join(repo, "README.md"), "smoke\n");
    const gitAdd = run("git", ["-C", repo, "add", "README.md"]);
    expect(gitAdd.code).toBe(0);
    const gitCommit = run(
      "git",
      ["-C", repo, "-c", "user.name=Smoke Test", "-c", "user.email=smoke@example.invalid", "commit", "-q", "-m", "init"]
    );
    expect(gitCommit.code).toBe(0);

    const identity = currentIdentity();
    fs.mkdirSync(eventDir, { recursive: true });
    fs.chownSync(eventDir, -1, identity.primaryGid);
    fs.chmodSync(eventDir, 0o750);

    const agent = net.createServer();
    await new Promise<void>((resolve, reject) => {
      agent.once("error", reject);
      agent.listen(sshSocket, () => resolve());
    });

    const baseEnv: Record<string, string | undefined> = {
      ...isolatedInheritedEnv(),
      PATH: `${sshDir}:${process.env.PATH ?? ""}`,
      PI_SHARED_DIR: sharedDir,
      SSH_AUTH_SOCK: sshSocket,
    };
    const runWorkspaceVerify = (extra: Record<string, string | undefined> = {}) => {
      const env = { ...baseEnv, ...extra };
      if (extra.MOTO_AI_USAGE_DIR === undefined) delete env.MOTO_AI_USAGE_DIR;
      if (extra.MOTO_AI_USAGE_GROUP === undefined) delete env.MOTO_AI_USAGE_GROUP;
      const result = Bun.spawnSync(["/usr/bin/env", "bash", path.join(SCRIPTS, "workspace-verify.sh")], {
        cwd: repo,
        env: cleanEnv(env),
        stdout: "pipe",
        stderr: "pipe",
      });
      return {
        code: result.exitCode,
        stdout: result.stdout.toString(),
        stderr: result.stderr.toString(),
      };
    };

    try {
      // Default development environment remains disabled and does not touch local AI usage verification.
      const disabled = runWorkspaceVerify();
      expect(disabled.code).toBe(0);
      expect(disabled.stdout).not.toContain("Local AI usage input verified");

      // Actual opt-in path resolves ai-usage-local-verify.sh relative to the script, not cwd.
      const optIn = runWorkspaceVerify({
        MOTO_AI_USAGE_DIR: eventDir,
        MOTO_AI_USAGE_GROUP: String(identity.primaryGid),
      });
      expect(optIn.code).toBe(0);
      expect(optIn.stderr).not.toContain("unbound variable");
      expect(optIn.stdout).toContain("Local AI usage input verified");

      const event = makeEventFile(eventDir, "usage-event-1.json", identity.primaryGid);
      fs.chmodSync(event, 0o644);
      const unsafe = runWorkspaceVerify({
        MOTO_AI_USAGE_DIR: eventDir,
        MOTO_AI_USAGE_GROUP: String(identity.primaryGid),
      });
      expect(unsafe.code).not.toBe(0);
      expect(unsafe.stderr).toContain("Local AI usage input verification failed");
    } finally {
      await new Promise<void>((resolve) => agent.close(() => resolve()));
      try {
        fs.chmodSync(sharedDir, 0o755);
      } catch {
        // Temp cleanup follows in afterAll.
      }
    }
  });

  test("documentation describes the opt-in host provisioning and rebuild/launch flow without hardcoding a host GID", () => {
    const deploymentDocs = fs.readFileSync(path.join(REPO_ROOT, "docs/production-deployment.md"), "utf8");
    const architecture = fs.readFileSync(path.join(REPO_ROOT, "docs/architecture.md"), "utf8");
    const readme = fs.readFileSync(path.join(REPO_ROOT, "README.md"), "utf8");

    for (const doc of [deploymentDocs, architecture, readme]) {
      expect(doc).toContain("/var/lib/moto-dev-center-ai-usage-local");
      expect(doc).toContain("MOTO_AI_USAGE_LOCAL_GROUP_GID");
      expect(doc).toContain(".devcontainer/ai-usage-local/devcontainer.json");
      expect(doc).not.toMatch(/--group-add=[0-9]+/);
    }
    expect(deploymentDocs).toContain("Dev Containers: Rebuild Container");
    expect(deploymentDocs).toContain("scripts/ai-usage-local-host-check.sh");
    expect(deploymentDocs).toContain("scripts/ai-usage-local-verify.sh");
    expect(deploymentDocs).toContain("dev-moto-dev-center-ai-usage-smoke");
    expect(deploymentDocs).toContain("docker inspect -f '{{.Image}}' dev-moto-dev-center");
    expect(deploymentDocs).toContain("MOTO_DEV_CENTER_CONTAINER=\"$SMOKE_CONTAINER\"");
    expect(deploymentDocs).toContain("Moto Dev Center + Local AI Usage (opt-in)");
    expect(deploymentDocs).toContain("http://127.0.0.1:3000/api/ai-usage?period=daily");
    expect(deploymentDocs).toContain('select(.id == "pi_local")');
    expect(readme).toContain("scripts/ai-usage-local-host-check.sh");
  });
});
