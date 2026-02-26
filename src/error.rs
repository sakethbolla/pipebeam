use thiserror::Error;

/// All errors that PipeBeam can produce.
#[derive(Error, Debug)]
pub enum PipeBeamError {
    /// Configuration file could not be read or parsed.
    #[error("Configuration error: {0}")]
    Config(String),

    /// No webhook targets were configured or specified.
    #[error("No webhook targets configured. Set PIPEBEAM_SLACK_WEBHOOK, PIPEBEAM_GCHAT_WEBHOOK, or use a config file.")]
    NoTargets,

    /// Failed to spawn the child process.
    #[error("Failed to spawn process: {0}")]
    SpawnError(#[from] std::io::Error),

    /// A webhook POST request failed.
    #[error("Webhook error [{target}]: {message}")]
    WebhookError { target: String, message: String },

    /// The webhook returned HTTP 429 — rate limited.
    #[error("Rate limited by {target}, retry after {retry_after_secs}s")]
    RateLimited {
        target: String,
        retry_after_secs: u64,
    },
}
