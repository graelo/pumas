//! Structured measurements carried by one JSON Lines record.

use serde::{Deserialize, Serialize};

use crate::{Result, SocInfo, VmStats, metrics::Metrics};

/// One sample, with machine metadata repeated so each record stands alone.
#[derive(Debug, Deserialize, Serialize)]
pub struct Sample {
    /// Machine topology and approximate power ceilings.
    pub soc: SocInfo,
    /// CPU, GPU, power, thermal pressure, and memory measurements.
    pub metrics: Metrics,
    /// Numeric VM statistics, omitted in legacy export or when unavailable.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vm_stat: Option<VmStats>,
}

impl Sample {
    /// Decode one exported record, with or without the trailing newline.
    pub fn from_jsonl(line: &str) -> Result<Self> {
        Ok(serde_json::from_str(line)?)
    }

    /// Encode one compact record, including the terminating newline.
    pub fn to_jsonl(&self) -> String {
        // Keep the legacy Value encoder: its key order and float formatting
        // are part of the existing stdout golden test.
        let mut line = serde_json::json!(self).to_string();
        line.push('\n');
        line
    }
}
