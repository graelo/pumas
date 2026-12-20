#![warn(missing_docs)]

//! Blocking power and utilization sampling for Apple Silicon Macs.
//!
//! Discover the machine with [`Collector::discover`] and call
//! [`Collector::stream_jsonl`] on a blocking thread. Every line is a
//! standalone [`Sample`]. Sampling uses macOS's `powermetrics` and requires
//! root privileges.

mod backend;
mod error;
pub mod metrics;
mod modules;
mod sample;

pub use backend::{Collector, CollectorConfig, SampleMode};
pub use error::Error;
pub use modules::{soc::SocInfo, vm_stat::VmStats};
pub use sample::Sample;

/// Result of a collector operation.
pub type Result<T> = std::result::Result<T, Error>;
