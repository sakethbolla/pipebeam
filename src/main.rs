// PipeBeam binary entry point.
// All modules are re-exported from the library crate.

mod cli;

use clap::Parser;
use tracing::{error, info};

use cli::{Cli, Commands};
use pipebeam::alerts::AlertChecker;
use pipebeam::buffer::SmartBuffer;
use pipebeam::config::Config;
use pipebeam::error;
use pipebeam::formatter;
use pipebeam::runner;
use pipebeam::shell;
use pipebeam::webhook::Dispatcher;

#[tokio::main]
async fn main() {
    // Initialize tracing (respects RUST_LOG env var)
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_target(false)
        .init();

    let cli = Cli::parse();

    let result = match cli.command {
        Commands::Run {
            cmd,
            alert_patterns,
            alert_on_exit,
            flush_interval,
            buffer_size,
            stderr_only,
            stdout_only,
            config,
            targets,
        } => {
            run_command(
                cmd,
                alert_patterns,
                alert_on_exit,
                flush_interval,
                buffer_size,
                stderr_only,
                stdout_only,
                config,
                targets,
            )
            .await
        }
        Commands::Shell {
            config,
            targets,
            flush_interval,
        } => run_shell(config, targets, flush_interval).await,
        Commands::Test { config } => run_test(config).await,
    };

    if let Err(e) = result {
        error!("{}", e);
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_command(
    cmd: Vec<String>,
    alert_patterns: Vec<String>,
    alert_on_exit: bool,
    flush_interval: u64,
    buffer_size: usize,
    stderr_only: bool,
    stdout_only: bool,
    config_path: Option<String>,
    targets: Vec<String>,
) -> Result<(), error::PipeBeamError> {
    let config = Config::load(config_path.as_deref())?;

    // Merge CLI overrides into config
    let flush_ms = if flush_interval != 2000 {
        flush_interval
    } else {
        config.flush_interval_ms()
    };
    let max_bytes = if buffer_size != 3000 {
        buffer_size
    } else {
        config.max_buffer_bytes()
    };

    // Build alert patterns: merge config + CLI
    let mut patterns = config
        .alerts
        .as_ref()
        .and_then(|a| a.patterns.clone())
        .unwrap_or_default();
    patterns.extend(alert_patterns);

    let config_alert_on_exit = config
        .alerts
        .as_ref()
        .and_then(|a| a.alert_on_exit)
        .unwrap_or(false);
    let effective_alert_on_exit = alert_on_exit || config_alert_on_exit;

    let dispatcher = Dispatcher::from_config(&config, &targets)?;
    let alert_checker = AlertChecker::new(patterns, effective_alert_on_exit);

    let cmd_display = cmd.join(" ");
    info!("Running: {}", cmd_display);

    // Determine capture modes
    let capture_stdout = !stderr_only;
    let capture_stderr = !stdout_only;

    // Send start notification
    let start_msg = formatter::format_start_message(&cmd_display);
    dispatcher.send_message(&start_msg).await?;

    // Create channel and buffer
    let (tx, rx) = tokio::sync::mpsc::channel(1000);
    let mut smart_buffer = SmartBuffer::new(flush_ms, max_bytes);

    // Spawn the child process reader and buffer loop concurrently
    let dispatcher_ref = &dispatcher;
    let alert_checker_ref = &alert_checker;

    let (run_result, alert_count) = tokio::join!(
        runner::run_command(&cmd, tx, capture_stdout, capture_stderr),
        smart_buffer.run(rx, dispatcher_ref, alert_checker_ref)
    );

    let run_result = run_result?;

    // Check exit code for alerts
    let mut total_alerts = alert_count;
    if let Some(code) = run_result.exit_code {
        if let Some(_alert) = alert_checker.check_exit(code) {
            total_alerts += 1;
            let alert_msg = formatter::format_exit_alert(&cmd_display, code);
            dispatcher.send_alert(&alert_msg).await?;
        }
    }

    // Send completion notification
    let completion_msg = formatter::format_completion_message(
        &cmd_display,
        run_result.exit_code,
        run_result.duration,
        total_alerts,
    );
    dispatcher.send_message(&completion_msg).await?;

    info!(
        "Finished in {:.1}s with exit code {:?}",
        run_result.duration.as_secs_f64(),
        run_result.exit_code
    );

    // Propagate child exit code
    if let Some(code) = run_result.exit_code {
        if code != 0 {
            std::process::exit(code);
        }
    }

    Ok(())
}

async fn run_shell(
    config_path: Option<String>,
    targets: Vec<String>,
    flush_interval: u64,
) -> Result<(), error::PipeBeamError> {
    let config = Config::load(config_path.as_deref())?;

    let flush_ms = if flush_interval != 2000 {
        flush_interval
    } else {
        config.flush_interval_ms()
    };
    let max_bytes = config.max_buffer_bytes();

    let patterns = config
        .alerts
        .as_ref()
        .and_then(|a| a.patterns.clone())
        .unwrap_or_default();
    let alert_on_exit = config
        .alerts
        .as_ref()
        .and_then(|a| a.alert_on_exit)
        .unwrap_or(false);

    let dispatcher = Dispatcher::from_config(&config, &targets)?;
    let alert_checker = AlertChecker::new(patterns, alert_on_exit);

    eprintln!("PipeBeam shell mode — output is being streamed to webhooks.");
    eprintln!("Type 'exit' to quit.\n");

    shell::run_shell(&dispatcher, &alert_checker, flush_ms, max_bytes).await
}

async fn run_test(config_path: Option<String>) -> Result<(), error::PipeBeamError> {
    let config = Config::load(config_path.as_deref())?;
    let dispatcher = Dispatcher::from_config(&config, &[])?;

    eprintln!(
        "Testing {} webhook target(s): {}",
        dispatcher.sender_count(),
        dispatcher.sender_names().join(", ")
    );

    let test_msg = formatter::FormattedMessage {
        text: "PipeBeam test message — if you see this, your webhook is working!".to_string(),
        has_stderr: false,
        line_count: 1,
        timestamp: chrono::Local::now().format("%H:%M:%S").to_string(),
    };

    dispatcher.send_message(&test_msg).await?;

    eprintln!("Test message sent successfully!");
    Ok(())
}
