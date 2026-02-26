use std::time::Duration;

use tokio::sync::mpsc;
use tracing::debug;

use crate::alerts::{AlertChecker, AlertType};
use crate::formatter::{
    self, AlertMessage, FormattedMessage, OutputLine,
};
use crate::webhook::Dispatcher;

/// Smart buffer that accumulates output lines and flushes them to webhooks
/// based on two triggers:
/// 1. **Time trigger**: flush every `flush_interval` milliseconds
/// 2. **Size trigger**: flush when accumulated bytes exceed `max_bytes`
pub struct SmartBuffer {
    lines: Vec<OutputLine>,
    current_bytes: usize,
    max_bytes: usize,
    flush_interval: Duration,
}

impl SmartBuffer {
    /// Create a new SmartBuffer.
    pub fn new(flush_interval_ms: u64, max_bytes: usize) -> Self {
        SmartBuffer {
            lines: Vec::new(),
            current_bytes: 0,
            max_bytes,
            flush_interval: Duration::from_millis(flush_interval_ms),
        }
    }

    /// Push a line into the buffer. Returns true if the buffer should be flushed (size trigger).
    fn push(&mut self, line: OutputLine) -> bool {
        self.current_bytes += line.text.len();
        self.lines.push(line);
        self.current_bytes >= self.max_bytes
    }

    /// Drain all accumulated lines and reset the buffer.
    fn drain(&mut self) -> Vec<OutputLine> {
        self.current_bytes = 0;
        std::mem::take(&mut self.lines)
    }

    /// Returns true if the buffer has any pending lines.
    fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Run the main buffer loop, reading from the receiver, checking alerts,
    /// and flushing to the dispatcher on time/size triggers.
    ///
    /// Returns the total number of alerts fired.
    pub async fn run(
        &mut self,
        mut rx: mpsc::Receiver<OutputLine>,
        dispatcher: &Dispatcher,
        alert_checker: &AlertChecker,
    ) -> usize {
        let mut interval = tokio::time::interval(self.flush_interval);
        let mut alert_count: usize = 0;

        loop {
            tokio::select! {
                // Branch 1: new line from child process
                maybe_line = rx.recv() => {
                    match maybe_line {
                        Some(line) => {
                            // Check for alerts
                            if let Some(alert) = alert_checker.check_line(&line.text) {
                                alert_count += 1;
                                let alert_msg = match &alert {
                                    AlertType::PatternMatch { pattern, line } => {
                                        formatter::format_pattern_alert(pattern, line)
                                    }
                                    AlertType::NonZeroExit { code } => {
                                        formatter::format_exit_alert("", *code)
                                    }
                                };
                                send_alert(dispatcher, &alert_msg).await;
                            }

                            // Push to buffer, flush if size trigger hit
                            if self.push(line) {
                                debug!("Buffer size trigger — flushing {} lines", self.lines.len());
                                let lines = self.drain();
                                let msg = formatter::format_batch(&lines);
                                send_batch(dispatcher, &msg).await;
                            }
                        }
                        None => {
                            // Channel closed — child process done
                            debug!("Channel closed, flushing remaining {} lines", self.lines.len());
                            if !self.is_empty() {
                                let lines = self.drain();
                                let msg = formatter::format_batch(&lines);
                                send_batch(dispatcher, &msg).await;
                            }
                            break;
                        }
                    }
                }

                // Branch 2: time trigger
                _ = interval.tick() => {
                    if !self.is_empty() {
                        debug!("Timer trigger — flushing {} lines", self.lines.len());
                        let lines = self.drain();
                        let msg = formatter::format_batch(&lines);
                        send_batch(dispatcher, &msg).await;
                    }
                }
            }
        }

        alert_count
    }
}

/// Send a formatted batch to the dispatcher, logging any errors.
async fn send_batch(dispatcher: &Dispatcher, msg: &FormattedMessage) {
    if let Err(e) = dispatcher.send_message(msg).await {
        tracing::error!("Failed to send batch: {}", e);
    }
}

/// Send an alert to the dispatcher, logging any errors.
async fn send_alert(dispatcher: &Dispatcher, alert: &AlertMessage) {
    if let Err(e) = dispatcher.send_alert(alert).await {
        tracing::error!("Failed to send alert: {}", e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_buffer_push_and_drain() {
        let mut buf = SmartBuffer::new(2000, 100);
        assert!(buf.is_empty());

        let line = OutputLine {
            text: "hello".to_string(),
            source: crate::formatter::StreamSource::Stdout,
            timestamp: chrono::Utc::now(),
        };
        let should_flush = buf.push(line);
        assert!(!should_flush);
        assert!(!buf.is_empty());

        let drained = buf.drain();
        assert_eq!(drained.len(), 1);
        assert!(buf.is_empty());
    }

    #[test]
    fn test_buffer_size_trigger() {
        let mut buf = SmartBuffer::new(2000, 10); // 10 bytes max

        let line = OutputLine {
            text: "twelve chars".to_string(), // 12 bytes > 10
            source: crate::formatter::StreamSource::Stdout,
            timestamp: chrono::Utc::now(),
        };
        let should_flush = buf.push(line);
        assert!(should_flush);
    }
}
