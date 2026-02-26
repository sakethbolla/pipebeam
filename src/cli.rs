use clap::{Parser, Subcommand};

/// PipeBeam — Real-time stdout/stderr streaming to Slack and Google Chat webhooks.
///
/// Run any command and have its output streamed live to your team's chat channels.
/// Smart buffering prevents rate limits. Custom alerts catch errors instantly.
#[derive(Parser, Debug)]
#[command(name = "pipebeam", version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Execute a command and stream its output to configured webhooks.
    Run {
        /// The command and its arguments to execute.
        #[arg(last = true, required = true)]
        cmd: Vec<String>,

        /// Regex patterns that trigger an alert when matched in output.
        #[arg(long = "alert-pattern", num_args = 1)]
        alert_patterns: Vec<String>,

        /// Send an alert if the command exits with a non-zero code.
        #[arg(long = "alert-on-exit", default_value_t = false)]
        alert_on_exit: bool,

        /// Buffer flush interval in milliseconds.
        #[arg(long, default_value_t = 2000)]
        flush_interval: u64,

        /// Maximum buffer size in bytes before forcing a flush.
        #[arg(long, default_value_t = 3000)]
        buffer_size: usize,

        /// Only capture stderr (ignore stdout).
        #[arg(long, default_value_t = false)]
        stderr_only: bool,

        /// Only capture stdout (ignore stderr).
        #[arg(long, default_value_t = false)]
        stdout_only: bool,

        /// Path to a TOML config file (overrides default locations).
        #[arg(long)]
        config: Option<String>,

        /// Comma-separated list of targets: slack, gchat.
        #[arg(long, value_delimiter = ',')]
        targets: Vec<String>,
    },

    /// Start an interactive shell with output streamed to webhooks.
    Shell {
        /// Path to a TOML config file.
        #[arg(long)]
        config: Option<String>,

        /// Comma-separated list of targets: slack, gchat.
        #[arg(long, value_delimiter = ',')]
        targets: Vec<String>,

        /// Buffer flush interval in milliseconds.
        #[arg(long, default_value_t = 2000)]
        flush_interval: u64,
    },

    /// Validate webhook configuration by sending a test message.
    Test {
        /// Path to a TOML config file.
        #[arg(long)]
        config: Option<String>,
    },
}
