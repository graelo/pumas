#![warn(missing_docs)]

//! Pumas is a power usage monitor for Apple Silicon Macs.
//!
//! End-user documentation—installation, usage, and metrics—is maintained in
//! the [README](https://github.com/graelo/pumas#readme).

pub mod config;
pub mod error;
pub mod monitor;
mod ui;

/// Result type for this crate.
pub type Result<T> = std::result::Result<T, error::Error>;
