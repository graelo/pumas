//! Decode streaming measurements and prepare dashboard presentation.

pub(crate) mod frame;
mod history;
mod metric_key;
mod units;

#[cfg(test)]
mod tests;

use std::pin::Pin;

use pumas_collector::{
    Sample, SocInfo, VmStats,
    metrics::{ClusterMetrics, CpuMetrics, DvfmState, MemoryMetrics, Metrics},
};
use smol::stream::{Stream, StreamExt};

use crate::{
    Result,
    ui::session::{Session, render_header, render_soc_rows},
};

use frame::ColorRole::{Accent, Default as Def, GaugeFg, HistoryFg};
use frame::{
    CpuCluster, CpuFrame, CpuRow, Frame, FreqTable, GpuFrame, MemLine, MemSpan, MemoryFrame, Meter,
    OverviewFrame, SparkText, Thermals,
};
use history::{History, HistoryExt};
use metric_key::{ClusterId, MetricKey};

/// Overshoot keeping sparkline bars from touching the gauge above.
/// Applied everywhere except the Overview Package block.
const SPARKLINE_MAX_OVERSHOOT: f32 = 1.05;

/// Fixed sparkline window (in samples) for the per-core CPU/GPU rows.
const HISTORY_LENGTH: usize = 8;

pub(crate) struct DisplaySample {
    pub frame: Frame,
    /// Present only on the first successful sample.
    pub session: Option<Session>,
}

pub(crate) type DisplayStream = Pin<Box<dyn Stream<Item = Result<DisplaySample>> + Send + Sync>>;

/// Decode every line and update history before the app schedules a repaint.
pub(crate) fn from_jsonl(
    lines: impl Stream<Item = String> + Send + Sync + 'static,
    history_size: usize,
) -> DisplayStream {
    let mut history = History::new();
    let mut first = true;
    Box::pin(lines.map(move |line| {
        let sample = Sample::from_jsonl(&line)?;
        update_history(&mut history, &sample.soc, history_size, &sample.metrics);
        let session = std::mem::take(&mut first).then(|| Session {
            header: render_header(&sample.soc),
            soc_rows: render_soc_rows(&sample.soc),
        });
        Ok(DisplaySample {
            frame: build_frame(&sample, &history),
            session,
        })
    }))
}

fn cluster_active_ratio(cluster: &ClusterMetrics) -> f32 {
    if cluster.cpus.is_empty() {
        return 0.0;
    }
    cluster
        .cpus
        .iter()
        .map(|cpu| cpu.active_ratio as f32)
        .sum::<f32>()
        / cluster.cpus.len() as f32
}

fn freq_ratio(freq_mhz: f64, states: &[DvfmState]) -> f64 {
    let freqs = states.iter().map(|state| state.freq_mhz);
    let Some(min) = freqs.clone().min() else {
        return 0.0;
    };
    let max = freqs.max().unwrap_or(min);
    let min = f64::from(min);
    let max = f64::from(max);
    ((freq_mhz - min).max(0.0) / (max - min).max(1.0)).clamp(0.0, 1.0)
}

fn ram_usage_ratio(mem: &MemoryMetrics) -> f64 {
    if mem.ram_total == 0 {
        return 0.0;
    }
    (mem.ram_used as f64 / mem.ram_total as f64).min(1.0)
}

fn swap_usage_ratio(mem: &MemoryMetrics) -> f64 {
    if mem.swap_total == 0 {
        return 0.0;
    }
    mem.swap_used as f64 / mem.swap_total as f64
}

// ─── Display history ─────────────────────────────────────────────────────────

/// Push the current sample into every signal, creating signals on first sight.
/// Power signals scale to the SoC ceilings; memory to the reported totals; all
/// others to 100%.
fn update_history(history: &mut History, soc: &SocInfo, history_size: usize, metrics: &Metrics) {
    use history::Signal;

    // Active ratios.
    for (idx, e_cluster) in metrics.e_clusters.iter().enumerate() {
        let key = MetricKey::ClusterActivePercent(ClusterId::efficiency(idx as u8));
        history
            .entry(key)
            .or_insert(Signal::with_capacity(history_size, 100.0))
            .push(100.0 * cluster_active_ratio(e_cluster));

        for cpu in &e_cluster.cpus {
            push_cpu(history, history_size, cpu);
        }
    }

    for (idx, p_cluster) in metrics.p_clusters.iter().enumerate() {
        let key = MetricKey::ClusterActivePercent(ClusterId::performance(idx as u8));
        history
            .entry(key)
            .or_insert(Signal::with_capacity(history_size, 100.0))
            .push(100.0 * cluster_active_ratio(p_cluster));

        for cpu in &p_cluster.cpus {
            push_cpu(history, history_size, cpu);
        }
    }

    for (idx, s_cluster) in metrics.s_clusters.iter().enumerate() {
        let key = MetricKey::ClusterActivePercent(ClusterId::super_core(idx as u8));
        history
            .entry(key)
            .or_insert(Signal::with_capacity(history_size, 100.0))
            .push(100.0 * cluster_active_ratio(s_cluster));

        for cpu in &s_cluster.cpus {
            push_cpu(history, history_size, cpu);
        }
    }

    history
        .entry(MetricKey::GpuActivePercent)
        .or_insert(Signal::with_capacity(history_size, 100.0))
        .push(100.0 * metrics.gpu.active_ratio as f32);

    history
        .entry(MetricKey::GpuFreqPercent)
        .or_insert(Signal::with_capacity(history_size, 100.0))
        .push(100.0 * freq_ratio(metrics.gpu.freq_mhz, &metrics.gpu.dvfm_states) as f32);

    history
        .entry(MetricKey::AneActivePercent)
        .or_insert(Signal::with_capacity(history_size, 100.0))
        .push(100.0 * metrics.consumption.ane_w / soc.max_ane_w as f32);

    // Power consumption.
    history
        .entry(MetricKey::CpuPowerW)
        .or_insert(Signal::with_capacity(history_size, soc.max_cpu_w as f32))
        .push(metrics.consumption.cpu_w);

    history
        .entry(MetricKey::GpuPowerW)
        .or_insert(Signal::with_capacity(history_size, soc.max_gpu_w as f32))
        .push(metrics.consumption.gpu_w);

    history
        .entry(MetricKey::AnePowerW)
        .or_insert(Signal::with_capacity(history_size, soc.max_ane_w as f32))
        .push(metrics.consumption.ane_w);

    history
        .entry(MetricKey::PackagePowerW)
        .or_insert(Signal::with_capacity(
            history_size,
            soc.max_package_w as f32,
        ))
        .push(metrics.consumption.package_w);

    // Memory usage.
    history
        .entry(MetricKey::RamUsageBytes)
        .or_insert(Signal::with_capacity(
            history_size,
            metrics.memory.ram_total as f32,
        ))
        .push(metrics.memory.ram_used as f32);

    history
        .entry(MetricKey::SwapUsageBytes)
        .or_insert(Signal::with_capacity(
            history_size,
            metrics.memory.swap_total as f32,
        ))
        .push(metrics.memory.swap_used as f32);
}

/// Push a single CPU core's activity + frequency ratios into the history.
fn push_cpu(history: &mut History, history_size: usize, cpu: &CpuMetrics) {
    use history::Signal;

    history
        .entry(MetricKey::CpuActivePercent(cpu.id))
        .or_insert(Signal::with_capacity(history_size, 100.0))
        .push(100.0 * cpu.active_ratio as f32);

    history
        .entry(MetricKey::CpuFreqPercent(cpu.id))
        .or_insert(Signal::with_capacity(history_size, 100.0))
        .push(100.0 * freq_ratio(cpu.freq_mhz, &cpu.dvfm_states) as f32);
}

// ─── Frame builder ──────────────────────────────────────────────────────────

/// Prepare the latest reading and history for the dashboard's tab views.
fn build_frame(sample: &Sample, history: &History) -> Frame {
    let metrics = &sample.metrics;
    Frame {
        thermals: build_thermals(metrics),
        overview: build_overview(metrics, &sample.soc, history),
        cpu: build_cpu(metrics, history),
        gpu: build_gpu(metrics, history),
        memory: build_memory(metrics, sample.vm_stat.as_ref()),
    }
}

fn build_overview(metrics: &Metrics, soc: &SocInfo, history: &History) -> OverviewFrame {
    let cpu_pow = history.get_or_default(&MetricKey::CpuPowerW);
    let cpu_summary = format!(
        "{} (peak: {})",
        units::watts2(metrics.consumption.cpu_w),
        units::watts2(cpu_pow.peak)
    );

    let e_meters = metrics
        .e_clusters
        .iter()
        .enumerate()
        .map(|(idx, c)| cluster_meter(c, ClusterId::efficiency(idx as u8), history))
        .collect();
    let p_meters = metrics
        .p_clusters
        .iter()
        .enumerate()
        .map(|(idx, c)| cluster_meter(c, ClusterId::performance(idx as u8), history))
        .collect();
    let s_meters = metrics
        .s_clusters
        .iter()
        .enumerate()
        .map(|(idx, c)| cluster_meter(c, ClusterId::super_core(idx as u8), history))
        .collect();

    // GPU.
    let gpu = &metrics.gpu;
    let gpu_act = history.get_or_default(&MetricKey::GpuActivePercent);
    let gpu_pow = history.get_or_default(&MetricKey::GpuPowerW);
    let gpu_meter = Meter {
        title: format!(
            "GPU: {} @ {} | {} (peak: {} | {})",
            units::percent1(gpu.active_ratio * 100.0),
            units::mhz(gpu.freq_mhz),
            units::watts2(metrics.consumption.gpu_w),
            units::percent1(gpu_act.peak),
            units::watts2(gpu_pow.peak)
        ),
        ratio: gpu.active_ratio,
        spark: gpu_act.as_slice().to_vec(),
        spark_max: (SPARKLINE_MAX_OVERSHOOT * gpu_act.max) as u64,
    };

    // ANE.
    let ane_ratio = metrics.consumption.ane_w as f64 / soc.max_ane_w;
    let ane_act = history.get_or_default(&MetricKey::AneActivePercent);
    let ane_pow = history.get_or_default(&MetricKey::AnePowerW);
    let ane_meter = Meter {
        title: format!(
            "ANE: {} | {} (peak: {} | {})",
            units::percent1(ane_ratio * 100.0),
            units::watts2(metrics.consumption.ane_w),
            units::percent1(ane_act.peak),
            units::watts2(ane_pow.peak)
        ),
        ratio: ane_ratio,
        spark: ane_act.as_slice().to_vec(),
        spark_max: (SPARKLINE_MAX_OVERSHOOT * ane_act.max) as u64,
    };

    let gpu_summary = format!(
        "GPU {:.1}% · ANE {:.1}% · {}",
        gpu.active_ratio * 100.0,
        ane_ratio * 100.0,
        units::watts2(metrics.consumption.gpu_w),
    );

    // Package (no overshoot).
    let pkg = history.get_or_default(&MetricKey::PackagePowerW);
    let package = SparkText {
        summary: format!(
            "{} (peak: {})",
            units::watts2(metrics.consumption.package_w),
            units::watts2(pkg.peak)
        ),
        spark: pkg.as_slice().to_vec(),
        spark_max: pkg.max as u64,
    };

    // Memory & swap.
    let mem = &metrics.memory;
    let ram_sig = history.get_or_default(&MetricKey::RamUsageBytes);
    let ram_ratio = ram_usage_ratio(mem);
    let ram = Meter {
        title: format!(
            "Memory Used: {} = {} / {} (peak: {} = {})",
            units::percent1(ram_ratio * 100.0),
            units::bibytes1(mem.ram_used as f64),
            units::bibytes1(mem.ram_total as f64),
            units::percent1(ram_sig.peak / mem.ram_total as f32 * 100.0),
            units::bibytes1(ram_sig.peak),
        ),
        ratio: ram_ratio,
        spark: ram_sig.as_slice().to_vec(),
        spark_max: (SPARKLINE_MAX_OVERSHOOT * ram_sig.max) as u64,
    };

    let swap_sig = history.get_or_default(&MetricKey::SwapUsageBytes);
    let swap_ratio = swap_usage_ratio(mem);
    let swap = Meter {
        title: format!(
            "SWAP: {} = {} / {} (peak: {})",
            units::percent1(swap_ratio * 100.0),
            units::bibytes1(mem.swap_used as f64),
            units::bibytes1(mem.swap_total as f64),
            units::bibytes1(swap_sig.peak),
        ),
        ratio: swap_ratio,
        spark: swap_sig.as_slice().to_vec(),
        spark_max: (SPARKLINE_MAX_OVERSHOOT * swap_sig.max) as u64,
    };

    let memory_summary = format!(
        "RAM {:.1}% · SWAP {:.1}% · {} RAM used",
        ram_ratio * 100.0,
        swap_ratio * 100.0,
        units::bibytes1(mem.ram_used as f64),
    );

    OverviewFrame {
        cpu_summary,
        e_meters,
        p_meters,
        s_meters,
        gpu_summary,
        gpu: gpu_meter,
        ane: ane_meter,
        package,
        memory_summary,
        ram,
        swap,
    }
}

/// Build an Overview cluster meter (full-history sparkline, 1.05 overshoot).
fn cluster_meter(cluster: &ClusterMetrics, id: ClusterId, history: &History) -> Meter {
    let sig = history.get_or_default(&MetricKey::ClusterActivePercent(id));
    Meter {
        title: format!(
            "{}: {} @ {} (peak: {})",
            cluster.name,
            units::percent1(cluster_active_ratio(cluster) * 100.0),
            units::mhz(cluster.freq_mhz),
            units::percent1(sig.peak)
        ),
        ratio: cluster_active_ratio(cluster) as f64,
        spark: sig.as_slice().to_vec(),
        spark_max: (SPARKLINE_MAX_OVERSHOOT * sig.max) as u64,
    }
}

fn build_thermals(metrics: &Metrics) -> Thermals {
    Thermals {
        pressure: metrics.thermal_pressure.clone(),
        is_nominal: metrics.thermal_pressure == "Nominal",
    }
}

fn build_cpu(metrics: &Metrics, history: &History) -> CpuFrame {
    let clusters = metrics
        .e_clusters
        .iter()
        .chain(metrics.p_clusters.iter())
        .chain(metrics.s_clusters.iter())
        .map(|c| cpu_cluster(c, history))
        .collect();

    CpuFrame {
        clusters,
        freq_table: cpu_freq_table(metrics),
    }
}

fn cpu_cluster(cluster: &ClusterMetrics, history: &History) -> CpuCluster {
    CpuCluster {
        name: cluster.name.clone(),
        cpus: cluster.cpus.iter().map(|c| cpu_row(c, history)).collect(),
    }
}

fn cpu_row(cpu: &CpuMetrics, history: &History) -> CpuRow {
    let act = history.get_or_default(&MetricKey::CpuActivePercent(cpu.id));
    let freq = history.get_or_default(&MetricKey::CpuFreqPercent(cpu.id));
    CpuRow {
        id_label: format!("{:2} -", cpu.id),
        act_ratio: cpu.active_ratio,
        act_label: format!("{:.1}%", cpu.active_ratio * 100.0),
        act_spark: act.as_slice_last_n(HISTORY_LENGTH).to_vec(),
        act_spark_max: (SPARKLINE_MAX_OVERSHOOT * act.max) as u64,
        freq_value: units::mhz(cpu.freq_mhz),
        freq_ratio: freq_ratio(cpu.freq_mhz, &cpu.dvfm_states),
        freq_label: format!(
            "{:3.0}%",
            freq_ratio(cpu.freq_mhz, &cpu.dvfm_states) * 100.0
        ),
        freq_spark: freq.as_slice_last_n(HISTORY_LENGTH).to_vec(),
        freq_spark_max: (SPARKLINE_MAX_OVERSHOOT * freq.max) as u64,
    }
}

/// CPU DVFM frequency table.
fn cpu_freq_table(metrics: &Metrics) -> FreqTable {
    let e = first_cluster_freqs(&metrics.e_clusters);
    let p = first_cluster_freqs(&metrics.p_clusters);
    let s = first_cluster_freqs(&metrics.s_clusters);

    let mut rows: Vec<(String, String)> = Vec::new();
    if !e.is_empty() {
        rows.push(("E-Cluster:".into(), e));
    }
    if !p.is_empty() {
        rows.push(("P-Cluster:".into(), p));
    }
    if !s.is_empty() {
        rows.push(("S-Cluster:".into(), s));
    }
    rows.push((String::new(), String::new()));
    rows.push((
        "Note:".into(),
        "Hardware-wise, CPUs quickly shift between the above frequencies.".into(),
    ));
    FreqTable { rows }
}

/// Space-joined `{:4}` DVFM frequencies of the first cluster's first CPU.
fn first_cluster_freqs(clusters: &[ClusterMetrics]) -> String {
    clusters
        .first()
        .and_then(|c| c.cpus.first())
        .into_iter()
        .flat_map(|cpu| &cpu.dvfm_states)
        .map(|state| format!("{:4}", state.freq_mhz))
        .collect::<Vec<_>>()
        .join(" ")
}

fn build_gpu(metrics: &Metrics, history: &History) -> GpuFrame {
    let gpu = &metrics.gpu;
    let act = history.get_or_default(&MetricKey::GpuActivePercent);
    let freq = history.get_or_default(&MetricKey::GpuFreqPercent);
    let pow = history.get_or_default(&MetricKey::GpuPowerW);

    let gpu_freqs = gpu
        .dvfm_states
        .iter()
        .map(|state| format!("{:4}", state.freq_mhz))
        .collect::<Vec<_>>()
        .join(" ");
    let freq_table = FreqTable {
        rows: vec![
            ("GPU:".into(), gpu_freqs),
            (String::new(), String::new()),
            (
                "Note:".into(),
                "Hardware-wise, GPUs quickly shift between the above frequencies.".into(),
            ),
        ],
    };

    GpuFrame {
        act_ratio: gpu.active_ratio,
        act_label: format!("{:.1}%", gpu.active_ratio * 100.0),
        act_spark: act.as_slice_last_n(HISTORY_LENGTH).to_vec(),
        act_spark_max: (SPARKLINE_MAX_OVERSHOOT * act.max) as u64,
        freq_value: units::mhz(gpu.freq_mhz),
        freq_ratio: freq_ratio(gpu.freq_mhz, &gpu.dvfm_states),
        freq_label: format!(
            "{:3.0}%",
            freq_ratio(gpu.freq_mhz, &gpu.dvfm_states) * 100.0
        ),
        freq_spark: freq.as_slice_last_n(HISTORY_LENGTH).to_vec(),
        freq_spark_max: (SPARKLINE_MAX_OVERSHOOT * freq.max) as u64,
        power_value: units::watts2(metrics.consumption.gpu_w),
        power_spark: pow.as_slice_last_n(HISTORY_LENGTH).to_vec(),
        power_spark_max: (SPARKLINE_MAX_OVERSHOOT * pow.max) as u64,
        peak_text: format!(
            "Peak: {} | {}",
            units::percent1(act.peak),
            units::watts2(pow.peak)
        ),
        freq_table,
    }
}

/// Prepare the Memory tab from the numerical readings in the sample.
fn build_memory(metrics: &Metrics, vm: Option<&VmStats>) -> MemoryFrame {
    let vm_lines = match vm {
        Some(vm) => {
            let page_to_gb =
                |pages: u64| (pages * vm.page_size) as f64 / (1024.0 * 1024.0 * 1024.0);
            let total_gb = vm.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
            let used_gb = vm.activity_monitor_memory_used() as f64 / (1024.0 * 1024.0 * 1024.0);

            vec![
                line(vec![
                    span("Physical Memory Total: ", Accent),
                    span(format!("{total_gb:.2} GB"), Def),
                ]),
                blank(),
                line(vec![span("═══ ACTIVITY MONITOR CALCULATION ═══", Accent)]),
                line(vec![
                    span("App Memory (Anonymous): ", GaugeFg),
                    span(format!("{:.2} GB", page_to_gb(vm.pages_anonymous)), Def),
                ]),
                line(vec![
                    span("Wired Memory:         + ", GaugeFg),
                    span(format!("{:.2} GB", page_to_gb(vm.pages_wired)), Def),
                ]),
                line(vec![
                    span("Compressed:           + ", GaugeFg),
                    span(format!("{:.2} GB", page_to_gb(vm.pages_compressed)), Def),
                ]),
                line(vec![span("                      ─────────", HistoryFg)]),
                line(vec![
                    span("Memory Used Total:      ", Accent),
                    span(format!("{used_gb:.2} GB"), Def),
                ]),
                blank(),
                line(vec![span("═══ OTHER MEMORY CATEGORIES ═══", HistoryFg)]),
                line(vec![
                    span("Cached Files:         ", GaugeFg),
                    span(format!("{:.2} GB", page_to_gb(vm.pages_file_backed)), Def),
                ]),
                line(vec![
                    span("Free:                 ", GaugeFg),
                    span(format!("{:.2} GB", page_to_gb(vm.pages_free)), Def),
                ]),
                line(vec![
                    span("Active:               ", GaugeFg),
                    span(format!("{:.2} GB", page_to_gb(vm.pages_active)), Def),
                ]),
                line(vec![
                    span("Inactive:             ", GaugeFg),
                    span(format!("{:.2} GB", page_to_gb(vm.pages_inactive)), Def),
                ]),
            ]
        }
        None => vec![
            line(vec![span("Failed to collect VM statistics", Def)]),
            line(vec![span("vm_stat command may not be available", Def)]),
        ],
    };

    let mem = &metrics.memory;
    let sysinfo_lines = vec![
        line(vec![
            span("RAM Used: ", Accent),
            span(
                format!(
                    "{} = {} / {} ({:.1}%)",
                    units::percent1(ram_usage_ratio(mem) * 100.0),
                    units::bibytes1(mem.ram_used as f64),
                    units::bibytes1(mem.ram_total as f64),
                    ram_usage_ratio(mem) * 100.0
                ),
                Def,
            ),
        ]),
        line(vec![
            span("Swap Used: ", Accent),
            span(
                format!(
                    "{} = {} / {}",
                    units::percent1(swap_usage_ratio(mem) * 100.0),
                    units::bibytes1(mem.swap_used as f64),
                    units::bibytes1(mem.swap_total as f64)
                ),
                Def,
            ),
        ]),
        blank(),
        line(vec![
            span("Note: ", HistoryFg),
            span(
                "RAM Used now uses vm_stat for Activity Monitor compatibility",
                Def,
            ),
        ]),
    ];

    MemoryFrame {
        vm_lines,
        sysinfo_lines,
    }
}

fn span(text: impl Into<String>, role: frame::ColorRole) -> MemSpan {
    MemSpan {
        text: text.into(),
        role,
    }
}

fn line(spans: Vec<MemSpan>) -> MemLine {
    MemLine { spans }
}

fn blank() -> MemLine {
    MemLine { spans: Vec::new() }
}
