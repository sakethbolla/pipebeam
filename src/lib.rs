//! PipeBeam — Real-time stdout/stderr streaming to Slack and Google Chat webhooks.
//!
//! This library crate re-exports the core modules so they can be used in
//! integration tests and potentially as a library by other crates.

pub mod alerts;
pub mod buffer;
pub mod config;
pub mod error;
pub mod formatter;
pub mod runner;
pub mod shell;
pub mod webhook;
