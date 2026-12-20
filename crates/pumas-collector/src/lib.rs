#![warn(missing_docs)]

//! Blocking power and utilization sampling for Apple Silicon Macs.
//!
//! Discover machine information once with [`Collector::discover`], then use
//! [`Collector::stream_frames`] or [`Collector::stream_json`] on a blocking
//! thread. Sampling uses macOS's `powermetrics` and requires root privileges.

mod backend;
mod error;
mod metric_key;
mod metrics;
mod modules;
mod units;

pub use backend::{Collector, CollectorConfig, frame};
pub use error::Error;
pub use modules::soc::SocInfo;

/// Result of a collector operation.
pub type Result<T> = std::result::Result<T, Error>;
