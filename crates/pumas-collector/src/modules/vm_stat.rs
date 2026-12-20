//! VM statistics from the macOS `vm_stat` command.
//!
//! This provides memory statistics that are closer to what Activity Monitor shows.

use std::{collections::HashMap, io, process::Command};

use serde::{Deserialize, Serialize};

/// Memory accounting from macOS `vm_stat`. All counts are in pages.
#[derive(Debug, Default, Deserialize, Serialize)]
pub struct VmStats {
    /// Size of a page, in bytes.
    pub page_size: u64,
    /// Active pages.
    pub pages_active: u64,
    /// Inactive pages.
    pub pages_inactive: u64,
    /// Wired pages.
    pub pages_wired: u64,
    /// File-backed pages.
    pub pages_file_backed: u64,
    /// Anonymous pages.
    pub pages_anonymous: u64,
    /// Pages occupied by the compressor.
    pub pages_compressed: u64,
    /// Free pages.
    pub pages_free: u64,
}

impl VmStats {
    /// Collect VM statistics by parsing `vm_stat` output.
    pub(crate) fn collect() -> io::Result<Self> {
        let output = Command::new("vm_stat").output()?;
        if !output.status.success() {
            return Err(io::Error::other("vm_stat exited unsuccessfully"));
        }
        let output = std::str::from_utf8(&output.stdout)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Self::parse(output)
    }

    fn parse(output: &str) -> io::Result<Self> {
        let mut stats = Self::default();
        let mut values = HashMap::new();

        // Parse the output
        for line in output.lines() {
            if let Some(page_size) =
                line.strip_prefix("Mach Virtual Memory Statistics: (page size of ")
            {
                if let Some(size_str) = page_size.strip_suffix(" bytes)") {
                    stats.page_size = size_str.parse().unwrap_or(0);
                }
            } else if line.contains(':') {
                let parts: Vec<&str> = line.split(':').collect();
                if parts.len() == 2 {
                    let key = parts[0].trim();
                    let value_str = parts[1].trim().trim_end_matches('.');
                    if let Ok(value) = value_str.parse::<u64>() {
                        values.insert(key, value);
                    }
                }
            }
        }

        if stats.page_size == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "missing vm_stat page size",
            ));
        }
        stats.pages_active = values.get("Pages active").copied().unwrap_or(0);
        stats.pages_inactive = values.get("Pages inactive").copied().unwrap_or(0);
        stats.pages_wired = values.get("Pages wired down").copied().unwrap_or(0);
        stats.pages_file_backed = values.get("File-backed pages").copied().unwrap_or(0);
        stats.pages_anonymous = values.get("Anonymous pages").copied().unwrap_or(0);
        stats.pages_compressed = values
            .get("Pages occupied by compressor")
            .copied()
            .unwrap_or(0);
        stats.pages_free = values.get("Pages free").copied().unwrap_or(0);

        Ok(stats)
    }

    /// Approximate Activity Monitor memory used (anonymous, wired, and
    /// compressed pages), in bytes.
    pub fn activity_monitor_memory_used(&self) -> u64 {
        (self.pages_anonymous + self.pages_wired + self.pages_compressed) * self.page_size
    }

    /// Total physical memory reported by `vm_stat`, in bytes.
    pub fn total_memory(&self) -> u64 {
        (self.pages_free + self.pages_active + self.pages_inactive + self.pages_wired)
            * self.page_size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_vm_counts_and_reject_missing_page_size() {
        let stats = VmStats::parse(concat!(
            "Mach Virtual Memory Statistics: (page size of 16384 bytes)\n",
            "Anonymous pages: 8.\n",
            "Pages wired down: 4.\n",
            "Pages occupied by compressor: 2.\n",
            "Pages free: 1.\n",
        ))
        .unwrap();
        assert_eq!(stats.page_size, 16384);
        assert_eq!(stats.activity_monitor_memory_used(), 14 * 16384);
        assert_eq!(stats.total_memory(), 5 * 16384);
        assert!(VmStats::parse("Pages free: 1.\n").is_err());
    }
}
