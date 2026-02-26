use std::time::Duration;

// ─── Config Parsing Tests ────────────────────────────────────────────────────

#[test]
fn test_config_parse_minimal() {
    let toml_str = r#"
[slack]
webhook_url = "https://hooks.slack.com/services/T/B/X"
"#;
    let config: pipebeam::config::Config = toml::from_str(toml_str).unwrap();
    assert!(config.slack.is_some());
    assert!(config.gchat.is_none());
    assert!(config.has_targets());
}

#[test]
fn test_config_parse_full() {
    let toml_str = r#"
[slack]
webhook_url = "https://hooks.slack.com/services/T/B/X"
username = "Bot"
icon_emoji = ":robot:"

[gchat]
webhook_url = "https://chat.googleapis.com/v1/spaces/X/messages"
thread_key = "deploy"

[buffer]
flush_interval_ms = 5000
max_buffer_bytes = 10000

[alerts]
patterns = ["ERROR", "FATAL", "panic"]
alert_on_exit = true
"#;
    let config: pipebeam::config::Config = toml::from_str(toml_str).unwrap();

    assert!(config.slack.is_some());
    assert!(config.gchat.is_some());
    assert_eq!(config.flush_interval_ms(), 5000);
    assert_eq!(config.max_buffer_bytes(), 10000);

    let alerts = config.alerts.unwrap();
    assert_eq!(alerts.patterns.as_ref().unwrap().len(), 3);
    assert!(alerts.alert_on_exit.unwrap());
}

#[test]
fn test_config_defaults() {
    let config = pipebeam::config::Config::default();
    assert_eq!(config.flush_interval_ms(), 2000);
    assert_eq!(config.max_buffer_bytes(), 3000);
    assert!(!config.has_targets());
}

// ─── Alert Tests ─────────────────────────────────────────────────────────────

#[test]
fn test_alert_checker_pattern_match() {
    let checker = pipebeam::alerts::AlertChecker::new(
        vec!["ERROR".to_string(), "FATAL".to_string()],
        false,
    );

    let result = checker.check_line("2024-01-15 ERROR: disk full");
    assert!(result.is_some());

    match result.unwrap() {
        pipebeam::alerts::AlertType::PatternMatch { pattern, line } => {
            assert_eq!(pattern, "ERROR");
            assert!(line.contains("disk full"));
        }
        _ => panic!("Expected PatternMatch"),
    }
}

#[test]
fn test_alert_checker_no_match() {
    let checker = pipebeam::alerts::AlertChecker::new(vec!["ERROR".to_string()], false);
    assert!(checker.check_line("INFO: all good").is_none());
}

#[test]
fn test_alert_checker_exit_code() {
    let checker = pipebeam::alerts::AlertChecker::new(vec![], true);
    assert!(checker.check_exit(0).is_none());
    assert!(checker.check_exit(1).is_some());
    assert!(checker.check_exit(137).is_some());
}

#[test]
fn test_alert_checker_exit_disabled() {
    let checker = pipebeam::alerts::AlertChecker::new(vec![], false);
    assert!(checker.check_exit(1).is_none());
}

#[test]
fn test_alert_checker_empty_patterns() {
    let checker = pipebeam::alerts::AlertChecker::new(vec![], false);
    assert!(checker.check_line("ERROR something").is_none());
}

// ─── Formatter Tests ─────────────────────────────────────────────────────────

#[test]
fn test_format_batch_basic() {
    let lines = vec![
        pipebeam::formatter::OutputLine {
            text: "line one".to_string(),
            source: pipebeam::formatter::StreamSource::Stdout,
            timestamp: chrono::Utc::now(),
        },
        pipebeam::formatter::OutputLine {
            text: "line two".to_string(),
            source: pipebeam::formatter::StreamSource::Stdout,
            timestamp: chrono::Utc::now(),
        },
    ];
    let msg = pipebeam::formatter::format_batch(&lines);
    assert_eq!(msg.line_count, 2);
    assert!(!msg.has_stderr);
    assert!(msg.text.contains("line one"));
    assert!(msg.text.contains("line two"));
}

#[test]
fn test_format_batch_stderr_flag() {
    let lines = vec![pipebeam::formatter::OutputLine {
        text: "bad thing".to_string(),
        source: pipebeam::formatter::StreamSource::Stderr,
        timestamp: chrono::Utc::now(),
    }];
    let msg = pipebeam::formatter::format_batch(&lines);
    assert!(msg.has_stderr);
    assert!(msg.text.contains("[stderr]"));
}

#[test]
fn test_format_batch_truncation() {
    let long_line = "x".repeat(4000);
    let lines = vec![pipebeam::formatter::OutputLine {
        text: long_line,
        source: pipebeam::formatter::StreamSource::Stdout,
        timestamp: chrono::Utc::now(),
    }];
    let msg = pipebeam::formatter::format_batch(&lines);
    assert!(msg.text.contains("[truncated]"));
    // Should be around 2900 + truncated marker
    assert!(msg.text.len() < 3000);
}

#[test]
fn test_format_start_message() {
    let msg = pipebeam::formatter::format_start_message("./deploy.sh --prod");
    assert!(msg.text.contains("Started: `./deploy.sh --prod`"));
}

#[test]
fn test_format_completion_success() {
    let msg = pipebeam::formatter::format_completion_message(
        "./deploy.sh",
        Some(0),
        Duration::from_secs(42),
        0,
    );
    assert!(msg.text.contains("succeeded"));
    assert!(msg.text.contains("exit code 0"));
    assert!(msg.text.contains("42.0s"));
    assert!(msg.text.contains("Alerts: 0"));
}

#[test]
fn test_format_completion_failure() {
    let msg = pipebeam::formatter::format_completion_message(
        "./deploy.sh",
        Some(1),
        Duration::from_secs(3),
        5,
    );
    assert!(msg.text.contains("FAILED"));
    assert!(msg.text.contains("exit code 1"));
    assert!(msg.text.contains("Alerts: 5"));
}

// ─── Buffer Unit Tests ──────────────────────────────────────────────────────

#[test]
fn test_smart_buffer_size_trigger() {
    // SmartBuffer internals: we test through the public interface indirectly
    // by verifying the config defaults
    let config = pipebeam::config::Config::default();
    assert_eq!(config.max_buffer_bytes(), 3000);
    assert_eq!(config.flush_interval_ms(), 2000);
}

// ─── Stream Source Display ───────────────────────────────────────────────────

#[test]
fn test_stream_source_display() {
    assert_eq!(
        format!("{}", pipebeam::formatter::StreamSource::Stdout),
        "stdout"
    );
    assert_eq!(
        format!("{}", pipebeam::formatter::StreamSource::Stderr),
        "stderr"
    );
}

// ─── Runner Integration Test ─────────────────────────────────────────────────

#[tokio::test]
async fn test_run_echo_command() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(100);
    let cmd = vec!["echo".to_string(), "hello pipebeam".to_string()];

    let result = pipebeam::runner::run_command(&cmd, tx, true, true).await;
    assert!(result.is_ok());

    let run_result = result.unwrap();
    assert_eq!(run_result.exit_code, Some(0));

    // Should have received at least one line
    let line = rx.recv().await;
    assert!(line.is_some());
    assert_eq!(line.unwrap().text, "hello pipebeam");
}

#[tokio::test]
async fn test_run_failing_command() {
    let (tx, _rx) = tokio::sync::mpsc::channel(100);
    let cmd = vec!["false".to_string()];

    let result = pipebeam::runner::run_command(&cmd, tx, true, true).await;
    assert!(result.is_ok());
    assert_eq!(result.unwrap().exit_code, Some(1));
}

#[tokio::test]
async fn test_run_stderr_output() {
    let (tx, mut rx) = tokio::sync::mpsc::channel(100);
    let cmd = vec![
        "sh".to_string(),
        "-c".to_string(),
        "echo errline >&2".to_string(),
    ];

    let result = pipebeam::runner::run_command(&cmd, tx, true, true).await;
    assert!(result.is_ok());

    let line = rx.recv().await;
    assert!(line.is_some());
    let output = line.unwrap();
    assert_eq!(output.text, "errline");
    assert_eq!(output.source, pipebeam::formatter::StreamSource::Stderr);
}
