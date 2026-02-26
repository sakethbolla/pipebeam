use chrono::{Local, Utc};

/// Represents a single line of output captured from a child process.
#[derive(Debug, Clone)]
pub struct OutputLine {
    pub text: String,
    pub source: StreamSource,
    pub timestamp: chrono::DateTime<Utc>,
}

/// Identifies which stream a line came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamSource {
    Stdout,
    Stderr,
}

impl std::fmt::Display for StreamSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StreamSource::Stdout => write!(f, "stdout"),
            StreamSource::Stderr => write!(f, "stderr"),
        }
    }
}

/// A batch of formatted output ready to send to a webhook.
#[derive(Debug, Clone)]
pub struct FormattedMessage {
    pub text: String,
    pub has_stderr: bool,
    pub line_count: usize,
    pub timestamp: String,
}

/// An alert message to send to webhooks.
#[derive(Debug, Clone)]
pub struct AlertMessage {
    pub title: String,
    pub detail: String,
    pub severity: AlertSeverity,
    pub timestamp: String,
}

/// Alert severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertSeverity {
    Warning,
    Critical,
}

/// Maximum character length for webhook message body.
const MAX_MESSAGE_CHARS: usize = 2900;

/// Format a batch of output lines into a single message.
pub fn format_batch(lines: &[OutputLine]) -> FormattedMessage {
    let has_stderr = lines.iter().any(|l| l.source == StreamSource::Stderr);
    let line_count = lines.len();

    let mut text = String::new();
    for line in lines {
        let prefix = match line.source {
            StreamSource::Stdout => "",
            StreamSource::Stderr => "[stderr] ",
        };
        text.push_str(prefix);
        text.push_str(&line.text);
        text.push('\n');
    }

    // Truncate if needed
    if text.len() > MAX_MESSAGE_CHARS {
        text.truncate(MAX_MESSAGE_CHARS);
        text.push_str("\n... [truncated]");
    }

    FormattedMessage {
        text,
        has_stderr,
        line_count,
        timestamp: Local::now().format("%H:%M:%S").to_string(),
    }
}

/// Format the "process started" notification.
pub fn format_start_message(command: &str) -> FormattedMessage {
    let timestamp = Local::now().format("%H:%M:%S").to_string();
    FormattedMessage {
        text: format!(
            "Started: `{}`\nTime: {}",
            command,
            Local::now().format("%Y-%m-%d %H:%M:%S")
        ),
        has_stderr: false,
        line_count: 0,
        timestamp,
    }
}

/// Format the "process completed" notification.
pub fn format_completion_message(
    command: &str,
    exit_code: Option<i32>,
    duration: std::time::Duration,
    alert_count: usize,
) -> FormattedMessage {
    let code_str = match exit_code {
        Some(code) => code.to_string(),
        None => "unknown (signal)".to_string(),
    };

    let status = if exit_code == Some(0) {
        "succeeded"
    } else {
        "FAILED"
    };

    let text = format!(
        "Completed: `{}`\nStatus: {} (exit code {})\nDuration: {:.1}s\nAlerts: {}",
        command,
        status,
        code_str,
        duration.as_secs_f64(),
        alert_count,
    );

    let timestamp = Local::now().format("%H:%M:%S").to_string();
    FormattedMessage {
        text,
        has_stderr: false,
        line_count: 0,
        timestamp,
    }
}

/// Format a pattern match alert.
pub fn format_pattern_alert(pattern: &str, line: &str) -> AlertMessage {
    AlertMessage {
        title: format!("Pattern matched: `{}`", pattern),
        detail: truncate_str(line, 500).to_string(),
        severity: AlertSeverity::Warning,
        timestamp: Local::now().format("%H:%M:%S").to_string(),
    }
}

/// Format a non-zero exit code alert.
pub fn format_exit_alert(command: &str, exit_code: i32) -> AlertMessage {
    AlertMessage {
        title: format!("Non-zero exit: `{}`", command),
        detail: format!("Process exited with code {}", exit_code),
        severity: AlertSeverity::Critical,
        timestamp: Local::now().format("%H:%M:%S").to_string(),
    }
}

/// Truncate a string to max_len characters, appending "..." if truncated.
fn truncate_str(s: &str, max_len: usize) -> &str {
    if s.len() <= max_len {
        s
    } else {
        &s[..max_len]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_batch_empty() {
        let msg = format_batch(&[]);
        assert_eq!(msg.text, "");
        assert_eq!(msg.line_count, 0);
        assert!(!msg.has_stderr);
    }

    #[test]
    fn test_format_batch_stdout_only() {
        let lines = vec![
            OutputLine {
                text: "hello".to_string(),
                source: StreamSource::Stdout,
                timestamp: Utc::now(),
            },
            OutputLine {
                text: "world".to_string(),
                source: StreamSource::Stdout,
                timestamp: Utc::now(),
            },
        ];
        let msg = format_batch(&lines);
        assert_eq!(msg.text, "hello\nworld\n");
        assert!(!msg.has_stderr);
        assert_eq!(msg.line_count, 2);
    }

    #[test]
    fn test_format_batch_with_stderr() {
        let lines = vec![
            OutputLine {
                text: "ok".to_string(),
                source: StreamSource::Stdout,
                timestamp: Utc::now(),
            },
            OutputLine {
                text: "error!".to_string(),
                source: StreamSource::Stderr,
                timestamp: Utc::now(),
            },
        ];
        let msg = format_batch(&lines);
        assert!(msg.has_stderr);
        assert!(msg.text.contains("[stderr] error!"));
    }

    #[test]
    fn test_format_batch_truncation() {
        let long_line = "x".repeat(4000);
        let lines = vec![OutputLine {
            text: long_line,
            source: StreamSource::Stdout,
            timestamp: Utc::now(),
        }];
        let msg = format_batch(&lines);
        assert!(msg.text.len() <= MAX_MESSAGE_CHARS + 20); // truncated marker
        assert!(msg.text.contains("[truncated]"));
    }

    #[test]
    fn test_format_start_message() {
        let msg = format_start_message("./deploy.sh");
        assert!(msg.text.contains("Started: `./deploy.sh`"));
    }

    #[test]
    fn test_format_completion_success() {
        let msg =
            format_completion_message("./deploy.sh", Some(0), std::time::Duration::from_secs(5), 0);
        assert!(msg.text.contains("succeeded"));
        assert!(msg.text.contains("exit code 0"));
    }

    #[test]
    fn test_format_completion_failure() {
        let msg =
            format_completion_message("./deploy.sh", Some(1), std::time::Duration::from_secs(3), 2);
        assert!(msg.text.contains("FAILED"));
        assert!(msg.text.contains("Alerts: 2"));
    }
}
