//! Metrics obtained via the sysinfo crate.
//!
//! Currently, this provides:
//! - Memory usage
//! - CPU usage per core, which is more accurate than the CPU usage obtained
//!   via powermetrics on M2 chips.

use sysinfo::{CpuRefreshKind, MemoryRefreshKind, System};

use super::vm_stat::VmStats;

pub(crate) struct CpuMetrics {
    /// CPU ID (0 - ...)
    pub(crate) id: u16,
    /// Activity ratio (0.0 - 1.0).
    pub(crate) active_ratio: f32,
}

pub(crate) struct MemoryMetrics {
    pub(crate) ram_total: u64,
    pub(crate) ram_used: u64,
    pub(crate) swap_total: u64,
    pub(crate) swap_used: u64,
}

pub(crate) struct Metrics {
    pub(crate) cpu_metrics: Vec<CpuMetrics>,
    pub(crate) memory_metrics: MemoryMetrics,
}

pub(crate) struct SystemState {
    system: System,
}

impl SystemState {
    pub(crate) fn new() -> Self {
        let mut system = System::new().expect("failed to initialize the sysinfo collector");
        system.refresh_cpu_specifics(CpuRefreshKind::nothing().with_usage());
        system.refresh_memory_specifics(MemoryRefreshKind::everything());
        Self { system }
    }

    pub(crate) fn latest_metrics(&mut self) -> (Metrics, Option<VmStats>) {
        self.system
            .refresh_cpu_specifics(CpuRefreshKind::nothing().with_usage());
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::default().with_ram());
        self.system
            .refresh_memory_specifics(MemoryRefreshKind::default().with_swap());

        let cpu_metrics = self
            .system
            .cpus()
            .iter()
            .map(|cpu| CpuMetrics {
                id: cpu.name().parse::<u16>().unwrap_or(0).saturating_sub(1),
                active_ratio: cpu.usage() / 100.0_f32,
            })
            .collect();

        // One VM reading supplies both RAM accounting and the optional full export.
        let vm_stats = VmStats::collect().ok();
        let memory_metrics = if let Some(vm_stats) = &vm_stats {
            MemoryMetrics {
                ram_total: self.system.total_memory(), // Use sysinfo for total memory (more reliable)
                ram_used: vm_stats.activity_monitor_memory_used(),
                swap_total: self.system.total_swap(),
                swap_used: self.system.used_swap(),
            }
        } else {
            // Fallback to sysinfo if vm_stat fails
            MemoryMetrics {
                ram_total: self.system.total_memory(),
                ram_used: self.system.used_memory(),
                swap_total: self.system.total_swap(),
                swap_used: self.system.used_swap(),
            }
        };

        (
            Metrics {
                cpu_metrics,
                memory_metrics,
            },
            vm_stats,
        )
    }
}
