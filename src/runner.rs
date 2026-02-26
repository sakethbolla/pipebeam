use std::process::Stdio;
use std::time::Instant;

use chrono::Utc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tracing::{debug, error};

use crate::formatter::{OutputLine, StreamSource};

/// Result of running a child process.
#[derive(Debug)]
pub struct RunResult {
    /// The exit code of the child process, or None if killed by signal.
    pub exit_code: Option<i32>,
    /// Wall-clock duration the process ran.
    pub duration: std::time::Duration,
}

/// Spawn a child process and stream its stdout/stderr through a channel.
///
/// Each line is tagged with its stream source and timestamp, then sent to `tx`.
/// Output is also tee'd to the real terminal so the user sees everything.
///
/// # Arguments
/// * `cmd` - The command parts (first element is the program, rest are args).
/// * `tx` - Channel sender for captured output lines.
/// * `capture_stdout` - Whether to capture stdout lines.
/// * `capture_stderr` - Whether to capture stderr lines.
pub async fn run_command(
    cmd: &[String],
    tx: mpsc::Sender<OutputLine>,
    capture_stdout: bool,
    capture_stderr: bool,
) -> Result<RunResult, crate::error::PipeBeamError> {
    if cmd.is_empty() {
        return Err(crate::error::PipeBeamError::Config(
            "Empty command".to_string(),
        ));
    }

    let program = &cmd[0];
    let args = &cmd[1..];

    debug!("Spawning: {} {:?}", program, args);

    let mut child = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let start = Instant::now();

    // Take ownership of stdout/stderr handles
    let child_stdout = child.stdout.take();
    let child_stderr = child.stderr.take();

    // Task: read stdout
    let tx_stdout = tx.clone();
    let stdout_handle = tokio::spawn(async move {
        if let Some(stdout) = child_stdout {
            let reader = BufReader::new(stdout);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                // Tee to real terminal
                println!("{}", line);

                if capture_stdout {
                    let output_line = OutputLine {
                        text: line,
                        source: StreamSource::Stdout,
                        timestamp: Utc::now(),
                    };
                    if tx_stdout.send(output_line).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    // Task: read stderr
    let tx_stderr = tx;
    let stderr_handle = tokio::spawn(async move {
        if let Some(stderr) = child_stderr {
            let reader = BufReader::new(stderr);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                // Tee to real terminal
                eprintln!("{}", line);

                if capture_stderr {
                    let output_line = OutputLine {
                        text: line,
                        source: StreamSource::Stderr,
                        timestamp: Utc::now(),
                    };
                    if tx_stderr.send(output_line).await.is_err() {
                        break;
                    }
                }
            }
        }
    });

    // Wait for both readers and the child to finish
    let (stdout_result, stderr_result, exit_status) =
        tokio::join!(stdout_handle, stderr_handle, child.wait());

    if let Err(e) = stdout_result {
        error!("stdout reader task failed: {}", e);
    }
    if let Err(e) = stderr_result {
        error!("stderr reader task failed: {}", e);
    }

    let exit_status = exit_status?;
    let duration = start.elapsed();

    debug!(
        "Process exited with {:?} in {:.1}s",
        exit_status.code(),
        duration.as_secs_f64()
    );

    Ok(RunResult {
        exit_code: exit_status.code(),
        duration,
    })
}
