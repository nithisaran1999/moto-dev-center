//! Fixed-argv Git execution with sanitized environment, bounded output, and
//! process-group timeout cleanup. No shell is ever invoked.

use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use moto_dev_center_core::operations::{INSPECTION_TIMEOUT_MS, MAX_GIT_OUTPUT_BYTES};

const FIXED_GIT_CANDIDATES: [&str; 3] = ["/usr/local/bin/git", "/usr/bin/git", "/bin/git"];

#[derive(Debug, Clone)]
pub struct GitRunner {
    git: PathBuf,
    timeout: Duration,
}

#[derive(Debug, Clone)]
pub struct GitOutput {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub truncated: bool,
}

impl GitOutput {
    #[must_use]
    pub fn stdout_trimmed(&self) -> &str {
        self.stdout.trim()
    }

    #[must_use]
    pub fn stderr_trimmed(&self) -> &str {
        self.stderr.trim()
    }
}

/// Locate the fixed trusted Git binary in known root-owned locations.
pub fn find_git() -> Result<PathBuf, String> {
    for candidate in FIXED_GIT_CANDIDATES {
        let path = Path::new(candidate);
        if let Ok(meta) = path.metadata()
            && meta.is_file()
            && meta.permissions().mode() & 0o111 != 0
        {
            return Ok(path.to_path_buf());
        }
    }
    Err(
        "fixed Git binary is not available at /usr/local/bin/git, /usr/bin/git, or /bin/git"
            .to_owned(),
    )
}

impl GitRunner {
    pub fn inspection() -> Result<Self, String> {
        Ok(Self {
            git: find_git()?,
            timeout: Duration::from_millis(INSPECTION_TIMEOUT_MS),
        })
    }

    pub fn with_timeout_ms(timeout_ms: u64) -> Result<Self, String> {
        Ok(Self {
            git: find_git()?,
            timeout: Duration::from_millis(timeout_ms),
        })
    }

    /// Run one exact Git argv in `project`. Callers supply only fixed reviewed
    /// subcommands and already-validated operands; no shell or arbitrary argv.
    pub fn run(&self, project: &Path, args: &[&str]) -> Result<GitOutput, String> {
        let mut command = Command::new(&self.git);
        command.env_clear();
        command.env("PATH", "/usr/bin:/bin");
        command.env("HOME", "/nonexistent");
        command.env("LC_ALL", "C");
        command.env("LANG", "C");
        command.env("GIT_CONFIG_NOSYSTEM", "1");
        command.env("GIT_CONFIG_SYSTEM", "/dev/null");
        command.env("GIT_CONFIG_GLOBAL", "/dev/null");
        command.env("GIT_TERMINAL_PROMPT", "0");
        command.env("GIT_PAGER", "cat");
        command.env("PAGER", "cat");
        command.arg("-C").arg(project);
        for (key, value) in [
            ("core.hooksPath", "/dev/null"),
            ("core.fsmonitor", "false"),
            ("core.progress", "false"),
            ("core.pager", "cat"),
            ("core.editor", "false"),
            ("core.askPass", ""),
        ] {
            command.arg("-c").arg(format!("{key}={value}"));
        }
        command.args(args);
        command.stdin(Stdio::null());
        command.stdout(Stdio::piped());
        command.stderr(Stdio::piped());

        // Put Git in its own process group so timeout cleanup terminates any
        // descendants that might still hold pipes open.
        // SAFETY: pre_exec runs only async-signal-safe setpgid between fork/exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setpgid(0, 0) == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            });
        }

        let mut child = command
            .spawn()
            .map_err(|error| format!("failed to start fixed Git binary: {error}"))?;
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let stdout_reader = thread::spawn(move || match stdout_pipe {
            Some(pipe) => read_bounded(pipe, MAX_GIT_OUTPUT_BYTES),
            None => (Vec::new(), false),
        });
        let stderr_reader = thread::spawn(move || match stderr_pipe {
            Some(pipe) => read_bounded(pipe, MAX_GIT_OUTPUT_BYTES),
            None => (Vec::new(), false),
        });

        let deadline = Instant::now() + self.timeout;
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) => {
                    if Instant::now() >= deadline {
                        timed_out = true;
                        // SAFETY: kill takes a pid number; negative pid targets
                        // the process group created for this child.
                        unsafe {
                            libc::kill(-(child.id() as i32), libc::SIGKILL);
                        }
                        let _ = child.wait();
                        break None;
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                Err(error) => {
                    // SAFETY: best-effort process-group cleanup on wait error.
                    unsafe {
                        libc::kill(-(child.id() as i32), libc::SIGKILL);
                    }
                    let _ = child.wait();
                    return Err(format!("failed to wait for Git command: {error}"));
                }
            }
        };

        let (stdout_bytes, stdout_truncated) = stdout_reader
            .join()
            .map_err(|_| "Git stdout reader thread failed".to_owned())?;
        let (stderr_bytes, stderr_truncated) = stderr_reader
            .join()
            .map_err(|_| "Git stderr reader thread failed".to_owned())?;
        let code = status.and_then(|status| status.code());
        Ok(GitOutput {
            success: !timed_out && status.is_some_and(|status| status.success()),
            code,
            stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
            stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
            timed_out,
            truncated: stdout_truncated || stderr_truncated,
        })
    }
}

fn read_bounded<R: Read>(mut reader: R, cap: usize) -> (Vec<u8>, bool) {
    let mut collected = Vec::new();
    let mut buffer = [0_u8; 4096];
    let mut truncated = false;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                if collected.len() < cap {
                    let remaining = cap - collected.len();
                    let take = remaining.min(count);
                    collected.extend_from_slice(&buffer[..take]);
                    if take < count {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    (collected, truncated)
}
