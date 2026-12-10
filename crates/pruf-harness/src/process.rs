//! Bounded agent subprocesses.
//!
//! Every adapter runs its agent through here so a run (or a `--version` probe)
//! can't outlive its timeout: the child is killed when the timeout fires or
//! when the caller drops the future (e.g. on cancellation).

use std::process::{Output, Stdio};
use std::time::{Duration, Instant};

use tokio::process::Command;

use crate::error::{HarnessError, Result};

/// How long a `--version` probe may take.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Run `cmd` to completion with no stdin, capturing its output. The child is
/// killed if `timeout` elapses or the returned future is dropped.
pub async fn run(mut cmd: Command, timeout: Duration, agent: &str) -> Result<Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let child = spawn(&mut cmd)
        .await
        .map_err(|e| HarnessError::ExecutionFailed(format!("couldn't start {agent}: {e}")))?;
    // Dropping `wait_with_output` on timeout drops the child, which kills it.
    match tokio::time::timeout(timeout, child.wait_with_output()).await {
        Ok(output) => {
            output.map_err(|e| HarnessError::ExecutionFailed(format!("{agent} failed to run: {e}")))
        }
        Err(_) => Err(HarnessError::Timeout(timeout.as_millis() as u64)),
    }
}

/// Spawn `cmd`, retrying briefly on ETXTBSY ("Text file busy"): on Linux an
/// executable that was just written can't be exec'd while another thread's
/// freshly forked child still holds its write descriptor. That's a race of
/// a few milliseconds, common with generated agent wrappers and test fakes.
async fn spawn(cmd: &mut Command) -> std::io::Result<tokio::process::Child> {
    let mut attempt = 0;
    loop {
        match cmd.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && attempt < 20 => {
                attempt += 1;
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            other => return other,
        }
    }
}

/// A finished run that exited successfully.
pub struct Finished {
    pub stdout: String,
    pub latency_ms: u64,
}

/// [`run`], treating a non-zero exit as an error that carries the agent's
/// last stderr line.
pub async fn run_checked(cmd: Command, timeout: Duration, agent: &str) -> Result<Finished> {
    let start = Instant::now();
    let output = run(cmd, timeout, agent).await?;
    let latency_ms = start.elapsed().as_millis() as u64;
    if !output.status.success() {
        return Err(exit_error(agent, &output));
    }
    Ok(Finished {
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        latency_ms,
    })
}

/// The error for an agent that exited unsuccessfully.
pub fn exit_error(agent: &str, output: &Output) -> HarnessError {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("no error output");
    HarnessError::ExecutionFailed(format!(
        "{agent} exited with {}: {}",
        output.status,
        detail.trim()
    ))
}

/// Run `<binary> --version` and return its first line.
pub async fn probe_version(binary: &str) -> Result<String> {
    let mut cmd = Command::new(binary);
    cmd.arg("--version");
    let out = run_checked(cmd, PROBE_TIMEOUT, binary).await?;
    Ok(out
        .stdout
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
        let path = dir.join("agent");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[tokio::test]
    async fn timeout_kills_the_child() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("pid");
        let bin = script(
            dir.path(),
            &format!("echo $$ > {}\nexec sleep 30", pid_file.display()),
        );
        let err = run(Command::new(&bin), Duration::from_millis(300), "agent")
            .await
            .unwrap_err();
        assert!(matches!(err, HarnessError::Timeout(300)), "{err}");

        let pid = std::fs::read_to_string(&pid_file).unwrap();
        // The kill is asynchronous; give the reaper a moment.
        let mut alive = true;
        for _ in 0..50 {
            alive = std::process::Command::new("kill")
                .args(["-0", pid.trim()])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success();
            if !alive {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(!alive, "agent {pid} still running after the timeout");
    }

    #[tokio::test]
    async fn non_zero_exit_is_an_error_with_stderr() {
        let dir = tempfile::tempdir().unwrap();
        let bin = script(dir.path(), "echo partial; echo 'auth failed' >&2; exit 3");
        let err = run_checked(Command::new(&bin), Duration::from_secs(5), "agent")
            .await
            .err()
            .unwrap()
            .to_string();
        assert!(err.contains("auth failed"), "{err}");
    }

    #[tokio::test]
    async fn probe_reads_the_version() {
        let dir = tempfile::tempdir().unwrap();
        let bin = script(dir.path(), "echo '1.2.3 (Agent)'");
        assert_eq!(
            probe_version(bin.to_str().unwrap()).await.unwrap(),
            "1.2.3 (Agent)"
        );
        assert!(probe_version("/nonexistent/agent").await.is_err());
    }
}
