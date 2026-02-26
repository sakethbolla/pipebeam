use async_trait::async_trait;

use crate::config::Config;
use crate::error::PipeBeamError;
use crate::formatter::{AlertMessage, FormattedMessage};

pub mod gchat;
pub mod slack;

/// Trait for sending messages to a webhook endpoint.
#[async_trait]
pub trait WebhookSender: Send + Sync {
    /// Send a batch of formatted output lines.
    async fn send_message(&self, message: &FormattedMessage) -> Result<(), PipeBeamError>;

    /// Send an alert notification (pattern match or exit code).
    async fn send_alert(&self, alert: &AlertMessage) -> Result<(), PipeBeamError>;

    /// Human-readable name of this webhook target (e.g., "Slack", "Google Chat").
    fn name(&self) -> &str;
}

/// Fans out messages to all configured webhook senders.
pub struct Dispatcher {
    senders: Vec<Box<dyn WebhookSender>>,
}

impl Dispatcher {
    /// Build a Dispatcher from the loaded config and optional target filter.
    ///
    /// If `targets` is non-empty, only build senders whose name matches
    /// (e.g., "slack", "gchat").
    pub fn from_config(config: &Config, targets: &[String]) -> Result<Self, PipeBeamError> {
        let mut senders: Vec<Box<dyn WebhookSender>> = Vec::new();
        let filter_active = !targets.is_empty();

        // Slack
        if let Some(ref slack_config) = config.slack {
            if !filter_active || targets.iter().any(|t| t.eq_ignore_ascii_case("slack")) {
                senders.push(Box::new(slack::SlackSender::new(slack_config.clone())));
            }
        }

        // Google Chat
        if let Some(ref gchat_config) = config.gchat {
            if !filter_active || targets.iter().any(|t| t.eq_ignore_ascii_case("gchat")) {
                senders.push(Box::new(gchat::GChatSender::new(gchat_config.clone())));
            }
        }

        if senders.is_empty() {
            return Err(PipeBeamError::NoTargets);
        }

        Ok(Dispatcher { senders })
    }

    /// Send a formatted message to all configured senders sequentially.
    pub async fn send_message(&self, message: &FormattedMessage) -> Result<(), PipeBeamError> {
        for sender in &self.senders {
            if let Err(e) = sender.send_message(message).await {
                tracing::warn!("Failed to send to {}: {}", sender.name(), e);
            }
        }
        Ok(())
    }

    /// Send an alert to all configured senders sequentially.
    pub async fn send_alert(&self, alert: &AlertMessage) -> Result<(), PipeBeamError> {
        for sender in &self.senders {
            if let Err(e) = sender.send_alert(alert).await {
                tracing::warn!("Failed to send alert to {}: {}", sender.name(), e);
            }
        }
        Ok(())
    }

    /// Return the number of configured senders.
    pub fn sender_count(&self) -> usize {
        self.senders.len()
    }

    /// Return the names of all configured senders.
    pub fn sender_names(&self) -> Vec<&str> {
        self.senders.iter().map(|s| s.name()).collect()
    }
}
