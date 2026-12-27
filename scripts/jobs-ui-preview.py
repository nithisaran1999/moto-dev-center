#!/usr/bin/env python3
"""Temporary operator-accessible HTTPS Jobs UI preview (loopback only).

Isolated development fixture only: temporary self-signed localhost certificate,
temporary Argon2id test credential, temporary jobs SQLite database, and fixture
discovery data served by a local mock collector socket. Never touches production
state, credentials, or services; never executes workspace commands or launches
agents.

Usage:
    python3 scripts/jobs-ui-preview.py start [--port 18443]
    python3 scripts/jobs-ui-preview.py status
    python3 scripts/jobs-ui-preview.py stop
"""

import argparse
import http.client
import http.server
import json
import os
import shutil
import signal
import socket
import socketserver
import ssl
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
API_BIN = ROOT / "target/release/moto-dev-center-api"
STATIC_DIR = ROOT / "web/build"
DEFAULT_STATE = Path("/tmp/moto-jobs-ui-preview")

# Fixed temporary test credential ONLY (never used in production).
TEST_PASSPHRASE = "preview-test-passphrase"
TEST_PHC = "$argon2id$v=19$m=32768,t=1,p=1$qvAoUONh6XgHVs474vs6Zg$uNeD7FZtCBIh8sflTBhUJkYQ+DzCubLxEnt6pH+q8GI"
BASE_COMMIT = "0123456789abcdef0123456789abcdef01234567"
FIXTURE_PROJECTS = [
    "/tmp/moto-jobs-preview-project",
    "/tmp/moto jobs O'Brien fixture",
]
WORKTREE_ROOT = "/tmp/moto-jobs-preview-worktrees"


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def run(cmd, **kwargs):
    return subprocess.run(cmd, check=True, capture_output=True, text=True, **kwargs)


def state_path(state_dir: Path) -> Path:
    return state_dir / "state.json"


def load_state(state_dir: Path):
    path = state_path(state_dir)
    if not path.is_file():
        return None
    return json.loads(path.read_text())


def alive(pid: int) -> bool:
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def fixture_snapshot():
    return {
        "collected_at_unix_ms": int(time.time() * 1000),
        "environment": "container",
        "projects": [
            {
                "name": f"preview-fixture-{index}",
                "path": path,
                "branch": "main",
                "detached_head": False,
                "head_commit": BASE_COMMIT,
                "working_tree": {
                    "clean": True,
                    "staged": 0,
                    "unstaged": 0,
                    "untracked": 0,
                    "conflicted": 0,
                    "has_conflicts": False,
                },
                "remote": {"provider": "unknown", "sanitized_url": None},
                "worktrees": [],
            }
            for index, path in enumerate(FIXTURE_PROJECTS, start=1)
        ],
        "truncated": False,
    }


class CollectorServer(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True
    allow_reuse_address = True


class CollectorHandler(socketserver.StreamRequestHandler):
    def handle(self):
        line = self.rfile.readline()
        if not line:
            return
        try:
            request = json.loads(line)
        except Exception:
            return
        ok_body = {}
        if request.get("method") == "get_projects":
            ok_body["projects"] = fixture_snapshot()
        response = {
            "protocol_version": 1,
            "request_id": request.get("request_id"),
            "result": {"status": "ok", **ok_body},
        }
        try:
            self.wfile.write(json.dumps(response).encode() + b"\n")
        except OSError:
            pass


class ProxyHandler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def _forward(self):
        length = int(self.headers.get("Content-Length", "0") or "0")
        body = self.rfile.read(length) if length else None
        conn = http.client.HTTPConnection("127.0.0.1", self.server.api_port, timeout=10)
        headers = {
            k: v
            for k, v in self.headers.items()
            if k.lower() not in ("host", "connection", "transfer-encoding")
        }
        headers["Host"] = f"127.0.0.1:{self.server.api_port}"
        try:
            conn.request(self.command, self.path, body=body, headers=headers)
            resp = conn.getresponse()
            data = resp.read()
            self.send_response(resp.status)
            skip = {"transfer-encoding", "connection", "content-length"}
            for key, value in resp.getheaders():
                if key.lower() not in skip:
                    self.send_header(key, value)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            if data:
                self.wfile.write(data)
        except (ConnectionRefusedError, BrokenPipeError, OSError):
            pass
        finally:
            conn.close()

    do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = do_OPTIONS = _forward


class TLSServer(socketserver.ThreadingTCPServer):
    daemon_threads = True
    allow_reuse_address = True


def collector_main(socket_path: str):
    server = CollectorServer(socket_path, CollectorHandler)
    server.serve_forever()


def proxy_main(tls_port: int, api_port: int, cert: str, key: str):
    server = TLSServer(("127.0.0.1", tls_port), ProxyHandler)
    server.api_port = api_port
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ctx.load_cert_chain(cert, key)
    server.socket = ctx.wrap_socket(server.socket, server_side=True)
    server.serve_forever()


def spawn(module_args, log_path: Path, env=None):
    log = open(log_path, "ab")
    process = subprocess.Popen(
        module_args,
        env=env,
        stdout=log,
        stderr=subprocess.STDOUT,
        start_new_session=True,
    )
    log.close()
    return process.pid


def start(state_dir: Path, port: int | None):
    if not API_BIN.is_file() or not STATIC_DIR.is_dir():
        raise SystemExit("Run `just build` first (release API binary and static SPA are required).")
    state = load_state(state_dir)
    if state and any(alive(pid) for pid in state["pids"].values()):
        raise SystemExit(f"Preview already running; use `stop` first (state: {state_dir}).")
    if state_dir.exists():
        shutil.rmtree(state_dir)
    state_dir.mkdir(mode=0o700, parents=True)
    os.chmod(state_dir, 0o700)
    jobs_dir = state_dir / "jobs-state"
    jobs_dir.mkdir(mode=0o700)
    os.chmod(jobs_dir, 0o700)
    cert = state_dir / "cert.pem"
    key = state_dir / "key.pem"
    run([
        "openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes",
        "-keyout", str(key), "-out", str(cert), "-days", "1",
        "-subj", "/CN=localhost",
        "-addext", "subjectAltName=DNS:localhost,IP:127.0.0.1",
    ])
    os.chmod(key, 0o600)
    fingerprint = run([
        "openssl", "x509", "-in", str(cert), "-noout", "-fingerprint", "-sha256",
    ]).stdout.strip()

    tls_port = port or free_port()
    api_port = free_port()
    socket_path = str(state_dir / "collector.sock")
    origin = f"https://localhost:{tls_port}"

    env = os.environ.copy()
    for name in list(env):
        if name.startswith("MOTO_"):
            del env[name]
    env.update({
        "MOTO_DEV_CENTER_HOST": "127.0.0.1",
        "MOTO_DEV_CENTER_PORT": str(api_port),
        "MOTO_DEV_CENTER_REQUIRE_LOOPBACK": "true",
        "MOTO_DEV_CENTER_STATIC_DIR": str(STATIC_DIR),
        "MOTO_COLLECTOR_SOCKET": socket_path,
        "MOTO_COLLECTOR_REFRESH_INTERVAL_SECS": "1",
        "MOTO_COLLECTOR_STALE_AFTER_SECS": "30",
        "MOTO_TASKS_ENABLED": "false",
        "MOTO_JOBS_ENABLED": "true",
        "MOTO_JOBS_STATE_DIR": str(jobs_dir),
        "MOTO_JOBS_TRUSTED_ORIGIN": origin,
        "MOTO_JOBS_PASSPHRASE_HASH": TEST_PHC,
        "MOTO_JOBS_WORKTREE_ROOT": WORKTREE_ROOT,
        "MOTO_JOBS_IDLE_TTL_SECS": "900",
        "MOTO_JOBS_APPROVAL_TTL_SECS": "600",
        "MOTO_JOBS_INTAKE_TTL_SECS": "1800",
        "RUST_LOG": "moto_dev_center_api=warn,tower_http=warn",
    })

    pids = {
        "collector": spawn(
            [sys.executable, str(Path(__file__).resolve()), "--collector", socket_path],
            state_dir / "collector.log",
        ),
        "api": spawn([str(API_BIN)], state_dir / "api.log", env=env),
        "proxy": spawn(
            [
                sys.executable, str(Path(__file__).resolve()), "--proxy",
                str(tls_port), str(api_port), str(cert), str(key),
            ],
            state_dir / "proxy.log",
        ),
    }
    deadline = time.time() + 15
    ready = False
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(
                f"{origin}/api/health",
                context=ssl._create_unverified_context(),
                timeout=1,
            ) as response:
                if response.status == 200:
                    ready = True
                    break
        except Exception:
            time.sleep(0.1)
    if not ready:
        stop(state_dir)
        raise SystemExit(f"Preview failed to become ready; inspect {state_dir / 'api.log'}")

    state = {
        "pids": pids,
        "tls_port": tls_port,
        "api_port": api_port,
        "origin": origin,
        "cert": str(cert),
        "fingerprint": fingerprint,
        "jobs_db": str(jobs_dir / "jobs.sqlite3"),
        "state_dir": str(state_dir),
    }
    state_path(state_dir).write_text(json.dumps(state, indent=2))
    os.chmod(state_path(state_dir), 0o600)
    print("Temporary HTTPS Jobs UI preview is running (loopback only).")
    print(f"  URL:              {origin}/jobs")
    print(f"  Cert fingerprint: {fingerprint}")
    print(f"  Validate cert:    openssl x509 -in {cert} -noout -fingerprint -sha256")
    print(f"  Curl health:      curl --cacert {cert} {origin}/api/health")
    print(f"  Test passphrase:  {TEST_PASSPHRASE}")
    print(f"  Fixture project:  {FIXTURE_PROJECTS[0]}")
    print(f"  State dir:        {state_dir}")
    print(f"  Forward port:     ssh -L 18443:127.0.0.1:{tls_port} <host> (or VS Code port forwarding)")
    print(f"  Stop/cleanup:     python3 {Path(__file__).resolve()} stop")


def stop(state_dir: Path):
    state = load_state(state_dir)
    if not state:
        print(f"No preview state found at {state_dir}.")
        return
    for name in ("proxy", "api", "collector"):
        pid = state["pids"].get(name)
        if pid and alive(pid):
            try:
                os.kill(pid, signal.SIGTERM)
            except OSError:
                pass
    for _ in range(40):
        if not any(alive(pid) for pid in state["pids"].values()):
            break
        time.sleep(0.1)
    for name in ("proxy", "api", "collector"):
        pid = state["pids"].get(name)
        if pid and alive(pid):
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
    shutil.rmtree(state_dir, ignore_errors=True)
    print(f"Preview stopped and temporary state removed: {state_dir}")


def status(state_dir: Path):
    state = load_state(state_dir)
    if not state:
        print(f"No preview state found at {state_dir}.")
        return
    running = {name: alive(pid) for name, pid in state["pids"].items()}
    print(json.dumps({"origin": state["origin"], "pids": state["pids"], "running": running}, indent=2))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", nargs="?", choices=["start", "stop", "status"], default="start")
    parser.add_argument("--port", type=int, help="loopback HTTPS port (auto-assigned if omitted)")
    parser.add_argument("--state-dir", type=Path, default=DEFAULT_STATE)
    parser.add_argument("--collector", help=argparse.SUPPRESS)
    parser.add_argument("--proxy", nargs=4, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.collector:
        collector_main(args.collector)
    elif args.proxy:
        proxy_main(int(args.proxy[0]), int(args.proxy[1]), args.proxy[2], args.proxy[3])
    elif args.command == "start":
        start(args.state_dir, args.port)
    elif args.command == "stop":
        stop(args.state_dir)
    else:
        status(args.state_dir)


if __name__ == "__main__":
    main()
