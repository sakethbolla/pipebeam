use serde::Deserialize;
use std::path::PathBuf;
use tracing::debug;

use crate::error::PipeBeamError;

/// Top-level configuration for PipeBeam.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Config {
    pub slack: Option<SlackConfig>,
    pub gchat: Option<GChatConfig>,
    pub buffer: Option<BufferConfig>,
    pub alerts: Option<AlertConfig>,
}

/// Slack webhook configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct SlackConfig {
    pub webhook_url: String,
    pub username: Option<String>,
    pub icon_emoji: Option<String>,
}

/// Google Chat webhook configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct GChatConfig {
    pub webhook_url: String,
    pub thread_key: Option<String>,
}

/// Buffer tuning parameters.
#[derive(Debug, Clone, Deserialize)]
pub struct BufferConfig {
    pub flush_interval_ms: Option<u64>,
    pub max_buffer_bytes: Option<usize>,
}

/// Alert configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct AlertConfig {
    pub patterns: Option<Vec<String>>,
    pub alert_on_exit: Option<bool>,
}

impl Config {
    /// Load configuration with the following resolution order:
    /// 1. Defaults (empty)
    /// 2. ~/.config/pipebeam/config.toml
    /// 3. Explicit --config path
    /// 4. Environment variable overrides
    pub fn load(explicit_path: Option<&str>) -> Result<Config, PipeBeamError> {
        let mut config = Config::default();

        // Layer 2: default config file
        if let Some(default_path) = default_config_path() {
            if default_path.exists() {
                debug!("Loading default config from {:?}", default_path);
                let content = std::fs::read_to_string(&default_path).map_err(|e| {
                    PipeBeamError::Config(format!(
                        "Failed to read {}: {}",
                        default_path.display(),
                        e
                    ))
                })?;
                config = toml::from_str(&content).map_err(|e| {
                    PipeBeamError::Config(format!(
                        "Failed to parse {}: {}",
                        default_path.display(),
                        e
                    ))
                })?;
            }
        }

        // Layer 3: explicit --config file
        if let Some(path) = explicit_path {
            debug!("Loading explicit config from {}", path);
            let content = std::fs::read_to_string(path)
                .map_err(|e| PipeBeamError::Config(format!("Failed to read {}: {}", path, e)))?;
            config = toml::from_str(&content)
                .map_err(|e| PipeBeamError::Config(format!("Failed to parse {}: {}", path, e)))?;
        }

        // Layer 4: environment variable overrides
        if let Ok(url) = std::env::var("PIPEBEAM_SLACK_WEBHOOK") {
            debug!("Overriding Slack webhook from env");
            let slack = config.slack.get_or_insert_with(|| SlackConfig {
                webhook_url: String::new(),
                username: None,
                icon_emoji: None,
            });
            slack.webhook_url = url;
        }

        if let Ok(url) = std::env::var("PIPEBEAM_GCHAT_WEBHOOK") {
            debug!("Overriding Google Chat webhook from env");
            let gchat = config.gchat.get_or_insert_with(|| GChatConfig {
                webhook_url: String::new(),
                thread_key: None,
            });
            gchat.webhook_url = url;
        }

        Ok(config)
    }

    /// Returns the effective flush interval in milliseconds.
    pub fn flush_interval_ms(&self) -> u64 {
        self.buffer
            .as_ref()
            .and_then(|b| b.flush_interval_ms)
            .unwrap_or(2000)
    }

    /// Returns the effective max buffer size in bytes.
    pub fn max_buffer_bytes(&self) -> usize {
        self.buffer
            .as_ref()
            .and_then(|b| b.max_buffer_bytes)
            .unwrap_or(3000)
    }

    /// Returns true if any webhook target is configured.
    pub fn has_targets(&self) -> bool {
        self.slack.is_some() || self.gchat.is_some()
    }
}

/// Returns the default config path: ~/.config/pipebeam/config.toml
fn default_config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|p| p.join("pipebeam").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_is_empty() {
        let config = Config::default();
        assert!(config.slack.is_none());
        assert!(config.gchat.is_none());
        assert!(!config.has_targets());
    }

    #[test]
    fn test_parse_full_config() {
        let toml_str = r#"
[slack]
webhook_url = "https://hooks.slack.com/services/XXX"
username = "Bot"
icon_emoji = ":rocket:"

[gchat]
webhook_url = "https://chat.googleapis.com/v1/spaces/XXX"
thread_key = "deploy-123"

[buffer]
flush_interval_ms = 5000
max_buffer_bytes = 8000

[alerts]
patterns = ["ERROR", "FATAL"]
alert_on_exit = true
"#;
        let config: Config = toml::from_str(toml_str).unwrap();
        assert!(config.slack.is_some());
        assert!(config.gchat.is_some());
        assert_eq!(config.flush_interval_ms(), 5000);
        assert_eq!(config.max_buffer_bytes(), 8000);
        assert!(config.has_targets());

        let alerts = config.alerts.unwrap();
        assert_eq!(alerts.patterns.unwrap().len(), 2);
        assert_eq!(alerts.alert_on_exit.unwrap(), true);
    }

    #[test]
    fn test_defaults_when_buffer_missing() {
        let config = Config::default();
        assert_eq!(config.flush_interval_ms(), 2000);
        assert_eq!(config.max_buffer_bytes(), 3000);
    }
}
