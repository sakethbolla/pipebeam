use std::process::Stdio;

use chrono::Utc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use tracing::debug;

use crate::alerts::AlertChecker;
use crate::buffer::SmartBuffer;
use crate::formatter::{OutputLine, StreamSource};
use crate::webhook::Dispatcher;

/// Run an interactive shell with output streamed to webhooks.
///
/// Spawns the user's $SHELL (defaulting to /bin/bash) with stdin, stdout,
/// and stderr piped. Terminal input is forwarded to the child, and output
/// is tee'd to the real terminal while also being sent through the
/// buffer/webhook pipeline.
pub async fn run_shell(
    dispatcher: &Dispatcher,
    alert_checker: &AlertChecker,
    flush_interval_ms: u64,
    max_buffer_bytes: usize,
) -> Result<(), crate::error::PipeBeamError> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
    debug!("Starting shell: {}", shell);

    let mut child = Command::new(&shell)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let child_stdin = child.stdin.take();
    let child_stdout = child.stdout.take();
    let child_stderr = child.stderr.take();

    let (tx, rx) = mpsc::channel::<OutputLine>(1000);

    // Task: forward real stdin to child stdin
    let stdin_handle = tokio::spawn(async move {
        if let Some(mut child_in) = child_stdin {
            let stdin = tokio::io::stdin();
            let reader = BufReader::new(stdin);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let mut data = line.into_bytes();
                data.push(b'\n');
                if child_in.write_all(&data).await.is_err() {
                    break;
                }
            }
        }
    });

    // Task: read child stdout
    let tx_stdout = tx.clone();
    let stdout_handle = tokio::spawn(async move {
        if let Some(stdout) = child_stdout {
            let reader = BufReader::new(stdout);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                println!("{}", line);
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
    });

    // Task: read child stderr
    let tx_stderr = tx;
    let stderr_handle = tokio::spawn(async move {
        if let Some(stderr) = child_stderr {
            let reader = BufReader::new(stderr);
            let mut lines = reader.lines();
            while let Ok(Some(line)) = lines.next_line().await {
                eprintln!("{}", line);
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
    });

    // Run the buffer loop on the current task (not spawned, so references are fine)
    let mut buffer = SmartBuffer::new(flush_interval_ms, max_buffer_bytes);

    // We need to run the buffer loop and wait for child concurrently.
    // Since buffer.run() will finish when the channel is closed (all tx dropped),
    // and the channel closes when stdout/stderr reader tasks finish,
    // we can use tokio::select! to also wait on the child.
    let alert_count = buffer.run(rx, dispatcher, alert_checker).await;

    // Wait for the child process to exit
    let _status = child.wait().await?;

    // Clean up tasks
    stdin_handle.abort();
    let _ = stdout_handle.await;
    let _ = stderr_handle.await;

    debug!("Shell session ended with {} alerts", alert_count);

    Ok(())
}
