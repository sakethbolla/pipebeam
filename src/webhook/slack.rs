use async_trait::async_trait;
use serde_json::json;
use tracing::{debug, warn};

use crate::config::SlackConfig;
use crate::error::PipeBeamError;
use crate::formatter::{AlertMessage, AlertSeverity, FormattedMessage};
use crate::webhook::WebhookSender;

/// Maximum number of retries on HTTP 429 rate limit responses.
const MAX_RETRIES: u32 = 3;

/// Sends messages to Slack via incoming webhooks using Block Kit formatting.
pub struct SlackSender {
    config: SlackConfig,
    client: reqwest::Client,
}

impl SlackSender {
    pub fn new(config: SlackConfig) -> Self {
        SlackSender {
            config,
            client: reqwest::Client::new(),
        }
    }

    /// POST a JSON payload to the Slack webhook, retrying on 429.
    async fn post_payload(&self, payload: serde_json::Value) -> Result<(), PipeBeamError> {
        let mut retries = 0;

        loop {
            debug!("Sending to Slack (attempt {})", retries + 1);
            let response = self
                .client
                .post(&self.config.webhook_url)
                .json(&payload)
                .send()
                .await
                .map_err(|e| PipeBeamError::WebhookError {
                    target: "Slack".to_string(),
                    message: e.to_string(),
                })?;

            if response.status().is_success() {
                return Ok(());
            }

            if response.status() == reqwest::StatusCode::TOO_MANY_REQUESTS && retries < MAX_RETRIES
            {
                let retry_after = response
                    .headers()
                    .get("Retry-After")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(1);

                warn!(
                    "Slack rate limited, retrying after {}s (attempt {}/{})",
                    retry_after,
                    retries + 1,
                    MAX_RETRIES
                );

                tokio::time::sleep(std::time::Duration::from_secs(retry_after)).await;
                retries += 1;
                continue;
            }

            return Err(PipeBeamError::WebhookError {
                target: "Slack".to_string(),
                message: format!("HTTP {}", response.status()),
            });
        }
    }
}

#[async_trait]
impl WebhookSender for SlackSender {
    async fn send_message(&self, message: &FormattedMessage) -> Result<(), PipeBeamError> {
        let label = if message.has_stderr {
            ":warning: Output (contains stderr)"
        } else {
            ":terminal: Output"
        };

        let mut blocks = vec![
            json!({
                "type": "section",
                "text": {
                    "type": "mrkdwn",
                    "text": format!("*{}* — `{}`", label, message.timestamp)
                }
            }),
            json!({
                "type": "section",
                "text": {
                    "type": "mrkdwn",
                    "text": format!("```{}```", message.text)
                }
            }),
        ];

        if message.line_count > 0 {
            blocks.push(json!({
                "type": "context",
                "elements": [{
                    "type": "mrkdwn",
                    "text": format!("{} lines", message.line_count)
                }]
            }));
        }

        let mut payload = json!({ "blocks": blocks });

        if let Some(ref username) = self.config.username {
            payload["username"] = json!(username);
        }
        if let Some(ref emoji) = self.config.icon_emoji {
            payload["icon_emoji"] = json!(emoji);
        }

        self.post_payload(payload).await
    }

    async fn send_alert(&self, alert: &AlertMessage) -> Result<(), PipeBeamError> {
        let emoji = match alert.severity {
            AlertSeverity::Warning => ":warning:",
            AlertSeverity::Critical => ":rotating_light:",
        };

        let blocks = vec![
            json!({
                "type": "header",
                "text": {
                    "type": "plain_text",
                    "text": format!("{} Alert: {}", emoji, alert.title),
                    "emoji": true
                }
            }),
            json!({
                "type": "section",
                "text": {
                    "type": "mrkdwn",
                    "text": format!("```{}```", alert.detail)
                }
            }),
            json!({
                "type": "context",
                "elements": [{
                    "type": "mrkdwn",
                    "text": format!("Fired at {}", alert.timestamp)
                }]
            }),
        ];

        let mut payload = json!({ "blocks": blocks });

        if let Some(ref username) = self.config.username {
            payload["username"] = json!(username);
        }
        if let Some(ref emoji) = self.config.icon_emoji {
            payload["icon_emoji"] = json!(emoji);
        }

        self.post_payload(payload).await
    }

    fn name(&self) -> &str {
        "Slack"
    }
}
