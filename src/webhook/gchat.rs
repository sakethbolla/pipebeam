use async_trait::async_trait;
use serde_json::json;
use tracing::{debug, warn};

use crate::config::GChatConfig;
use crate::error::PipeBeamError;
use crate::formatter::{AlertMessage, AlertSeverity, FormattedMessage};
use crate::webhook::WebhookSender;

/// Maximum number of retries with exponential backoff.
const MAX_RETRIES: u32 = 3;
/// Base delay for exponential backoff in milliseconds.
const BASE_DELAY_MS: u64 = 500;

/// Sends messages to Google Chat via incoming webhooks.
pub struct GChatSender {
    config: GChatConfig,
    client: reqwest::Client,
}

impl GChatSender {
    pub fn new(config: GChatConfig) -> Self {
        GChatSender {
            config,
            client: reqwest::Client::new(),
        }
    }

    /// Build the effective webhook URL, appending threadKey if configured.
    fn effective_url(&self) -> String {
        let mut url = self.config.webhook_url.clone();
        if let Some(ref thread_key) = self.config.thread_key {
            let separator = if url.contains('?') { '&' } else { '?' };
            url.push(separator);
            url.push_str("threadKey=");
            url.push_str(thread_key);
        }
        url
    }

    /// POST a JSON payload to the Google Chat webhook with exponential backoff retry.
    async fn post_payload(&self, payload: serde_json::Value) -> Result<(), PipeBeamError> {
        let url = self.effective_url();
        let mut retries = 0;

        loop {
            debug!("Sending to Google Chat (attempt {})", retries + 1);
            let response = self
                .client
                .post(&url)
                .json(&payload)
                .send()
                .await
                .map_err(|e| PipeBeamError::WebhookError {
                    target: "Google Chat".to_string(),
                    message: e.to_string(),
                })?;

            if response.status().is_success() {
                return Ok(());
            }

            if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS && retries < MAX_RETRIES
            {
                let delay = BASE_DELAY_MS * 2u64.pow(retries);
                warn!(
                    "Google Chat rate limited, retrying after {}ms (attempt {}/{})",
                    delay,
                    retries + 1,
                    MAX_RETRIES
                );
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
                retries += 1;
                continue;
            }

            return Err(PipeBeamError::WebhookError {
                target: "Google Chat".to_string(),
                message: format!("HTTP {}", response.status()),
            });
        }
    }
}

#[async_trait]
impl WebhookSender for GChatSender {
    async fn send_message(&self, message: &FormattedMessage) -> Result<(), PipeBeamError> {
        let label = if message.has_stderr {
            "Output (contains stderr)"
        } else {
            "Output"
        };

        let text = format!(
            "*{} — {}*\n```\n{}\n```\n_{} lines_",
            label, message.timestamp, message.text, message.line_count
        );

        let payload = json!({ "text": text });
        self.post_payload(payload).await
    }

    async fn send_alert(&self, alert: &AlertMessage) -> Result<(), PipeBeamError> {
        let subtitle = match alert.severity {
            AlertSeverity::Warning => "Warning",
            AlertSeverity::Critical => "CRITICAL",
        };

        let payload = json!({
            "cardsV2": [{
                "cardId": "pipebeam-alert",
                "card": {
                    "header": {
                        "title": format!("PipeBeam Alert: {}", alert.title),
                        "subtitle": subtitle
                    },
                    "sections": [{
                        "widgets": [
                            {
                                "decoratedText": {
                                    "topLabel": "Detail",
                                    "text": alert.detail,
                                    "wrapText": true
                                }
                            },
                            {
                                "decoratedText": {
                                    "topLabel": "Time",
                                    "text": &alert.timestamp
                                }
                            }
                        ]
                    }]
                }
            }]
        });

        self.post_payload(payload).await
    }

    fn name(&self) -> &str {
        "Google Chat"
    }
}
