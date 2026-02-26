# PipeBeam

**Real-time stdout/stderr streaming to Slack and Google Chat webhooks.**

Run any command, and your team gets live output in their chat channel. Smart buffering avoids rate limits, and custom alerts catch errors instantly.

```bash
pipebeam run -- ./deploy.sh --production
```

---

## The Problem

- A cron job fails at 3 AM. Nobody notices until morning.
- A deployment script errors out silently while the engineer is grabbing coffee.
- CI logs are buried three clicks deep in a dashboard nobody checks.

Terminal output is ephemeral. If nobody is watching, critical errors vanish into the void.

**PipeBeam pipes your terminal output to where your team already lives**: Slack and Google Chat. Every line, streamed in real time, with smart alerts when something goes wrong.

## How It Works

```
┌──────────────┐     ┌──────────────┐     ┌─────────────────┐
│  Your Command │────▶│  PipeBeam    │────▶│  Your Terminal   │
│  (stdout/err) │     │  Smart Buffer│     │  (zero delay)    │
└──────────────┘     └──────┬───────┘     └─────────────────┘
                            │
                   ┌────────┴────────┐
                   │  Flush Trigger   │
                   │  (time or size)  │
                   └────────┬────────┘
                            │
                 ┌──────────┼──────────┐
                 ▼                     ▼
         ┌──────────────┐     ┌──────────────┐
         │    Slack      │     │  Google Chat  │
         │  Block Kit    │     │  Cards v2     │
         └──────────────┘     └──────────────┘
```

1. PipeBeam spawns your command as a child process
2. stdout and stderr are captured line-by-line via async readers
3. Every line is immediately printed to your terminal (zero interference)
4. Lines accumulate in a smart buffer with dual-trigger flushing
5. Formatted messages are POSTed to all configured webhook targets
6. Alert patterns are checked against every line in real time

## Features

- **Real-time streaming** -- stdout and stderr captured and forwarded as they happen
- **Smart buffering** -- dual-trigger flush (time interval + byte size) prevents rate limiting
- **Custom alerts** -- regex pattern matching on output, plus non-zero exit code detection
- **Interactive shell mode** -- wrap your entire shell session, not just one command
- **Dual webhook support** -- Slack (Block Kit) and Google Chat (Cards v2) simultaneously
- **Zero interference** -- all output is tee'd to your real terminal with no delay
- **Retry with backoff** -- automatic retry on HTTP 429 with Retry-After / exponential backoff
- **Layered configuration** -- defaults, config file, CLI flags, and environment variables
- **Exit code propagation** -- PipeBeam exits with your command's exit code

## Quick Start

### Install

```bash
# Build from source
git clone https://github.com/sakethbolla/pipebeam.git
cd pipebeam
cargo install --path .
```

### Configure

Create `~/.config/pipebeam/config.toml`:

```toml
[slack]
webhook_url = "https://hooks.slack.com/services/T.../B.../xxx"
username = "PipeBeam"
icon_emoji = ":satellite:"

[gchat]
webhook_url = "https://chat.googleapis.com/v1/spaces/.../messages?key=...&token=..."

[buffer]
flush_interval_ms = 2000
max_buffer_bytes = 3000

[alerts]
patterns = ["ERROR", "FATAL", "panic"]
alert_on_exit = true
```

Or use environment variables:

```bash
export PIPEBEAM_SLACK_WEBHOOK="https://hooks.slack.com/services/T.../B.../xxx"
export PIPEBEAM_GCHAT_WEBHOOK="https://chat.googleapis.com/v1/spaces/.../messages?key=...&token=..."
```

### Usage

```bash
# Stream a deployment script
pipebeam run -- ./deploy.sh --production

# Stream with custom alert patterns
pipebeam run --alert-pattern "ERROR" --alert-pattern "timeout" --alert-on-exit -- make build

# Only stream stderr
pipebeam run --stderr-only -- cargo test 2>&1

# Use a specific config file
pipebeam run --config ./my-config.toml -- npm run migrate

# Send only to Slack (skip Google Chat)
pipebeam run --targets slack -- ./backup.sh

# Interactive shell mode
pipebeam shell

# Validate your webhook configuration
pipebeam test
```

## Smart Buffering

PipeBeam does not send a webhook request for every single line of output. Instead, it uses a **dual-trigger smart buffer**:

| Trigger | Default | Description |
|---------|---------|-------------|
| **Time** | 2000ms | Flush the buffer every N milliseconds if non-empty |
| **Size** | 3000 bytes | Flush immediately when accumulated bytes exceed this threshold |

Whichever trigger fires first wins. This means:

- **Fast output** (e.g., `cat huge-log.txt`) flushes frequently via the size trigger, keeping messages a reasonable length
- **Slow output** (e.g., a build that prints one line every few seconds) flushes via the time trigger, so your team sees updates promptly
- **No output** produces no webhook requests at all -- no empty messages

Override the defaults via CLI flags or config:

```bash
pipebeam run --flush-interval 5000 --buffer-size 8000 -- ./slow-build.sh
```

## Custom Alerts

### Pattern Matching

Define regex patterns that trigger an instant alert when matched:

```bash
pipebeam run --alert-pattern "ERROR" --alert-pattern "FATAL" --alert-pattern "panic" -- ./app
```

Or in your config file:

```toml
[alerts]
patterns = ["ERROR", "FATAL", "panic", "segfault", "OOM"]
```

When a line matches, PipeBeam sends an alert immediately (outside the normal buffer cycle) so your team knows right away.

### Exit Code Alerts

```bash
pipebeam run --alert-on-exit -- ./deploy.sh
```

If the command exits with a non-zero code, PipeBeam sends a critical alert with the exit code and command name.

## Configuration

Configuration is resolved in layers (later layers override earlier ones):

| Layer | Source | Example |
|-------|--------|---------|
| 1 | Built-in defaults | `flush_interval_ms = 2000` |
| 2 | Default config file | `~/.config/pipebeam/config.toml` |
| 3 | Explicit `--config` flag | `--config ./project.toml` |
| 4 | Environment variables | `PIPEBEAM_SLACK_WEBHOOK=...` |

### All Options

| Option | Config Key | Env Var | CLI Flag | Default |
|--------|-----------|---------|----------|---------|
| Slack webhook URL | `slack.webhook_url` | `PIPEBEAM_SLACK_WEBHOOK` | -- | -- |
| Slack username | `slack.username` | -- | -- | -- |
| Slack icon emoji | `slack.icon_emoji` | -- | -- | -- |
| Google Chat webhook URL | `gchat.webhook_url` | `PIPEBEAM_GCHAT_WEBHOOK` | -- | -- |
| Google Chat thread key | `gchat.thread_key` | -- | -- | -- |
| Flush interval (ms) | `buffer.flush_interval_ms` | -- | `--flush-interval` | `2000` |
| Max buffer size (bytes) | `buffer.max_buffer_bytes` | -- | `--buffer-size` | `3000` |
| Alert patterns | `alerts.patterns` | -- | `--alert-pattern` | `[]` |
| Alert on non-zero exit | `alerts.alert_on_exit` | -- | `--alert-on-exit` | `false` |
| Target filter | -- | -- | `--targets` | all configured |
| Capture stdout only | -- | -- | `--stdout-only` | `false` |
| Capture stderr only | -- | -- | `--stderr-only` | `false` |

## Building from Source

```bash
git clone https://github.com/sakethbolla/pipebeam.git
cd pipebeam
cargo build --release

# Run tests
cargo test

# Run linter
cargo clippy

# Install to ~/.cargo/bin
cargo install --path .
```

## Tech Stack

| Component | Crate | Purpose |
|-----------|-------|---------|
| Async runtime | `tokio` | Process spawning, buffering, timers, I/O |
| CLI parsing | `clap` (derive) | Subcommands, flags, argument validation |
| HTTP client | `reqwest` | Webhook POST requests with retry |
| Serialization | `serde` + `serde_json` | Webhook payload construction |
| Config parsing | `toml` | TOML config file deserialization |
| Pattern matching | `regex` | Alert pattern RegexSet |
| Timestamps | `chrono` | Output timestamps, message formatting |
| Error handling | `thiserror` | Ergonomic custom error types |
| Logging | `tracing` | Structured diagnostic logging |
| Trait dispatch | `async-trait` | Async webhook sender trait |

## Project Structure

```
pipebeam/
├── Cargo.toml                 # Package manifest and dependencies
├── src/
│   ├── lib.rs                 # Library crate root (re-exports modules)
│   ├── main.rs                # Binary entry point, orchestration
│   ├── cli.rs                 # Clap derive CLI definitions
│   ├── config.rs              # TOML config + env var overlay
│   ├── runner.rs              # Child process spawn + stdout/stderr capture
│   ├── buffer.rs              # Smart buffer (time + size dual-trigger)
│   ├── webhook/
│   │   ├── mod.rs             # WebhookSender trait + Dispatcher
│   │   ├── slack.rs           # Slack Block Kit formatting + POST
│   │   └── gchat.rs           # Google Chat Cards v2 formatting + POST
│   ├── alerts.rs              # RegexSet pattern matching + exit code alerts
│   ├── shell.rs               # Interactive shell mode
│   ├── formatter.rs           # Message formatting, truncation, timestamps
│   └── error.rs               # thiserror custom error types
├── tests/
│   └── integration_test.rs    # Integration tests
├── examples/
│   └── pipebeam.toml          # Example configuration
├── .gitignore
├── README.md
└── LICENSE                    # MIT
```

## License

MIT -- see [LICENSE](LICENSE).
