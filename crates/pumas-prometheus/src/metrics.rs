//! Fixed Prometheus text-format gauges derived from one sample.

use std::fmt::Write as _;

use pumas_collector::metrics::{CpuMetrics, Metrics};

pub(crate) fn encode(metrics: &Metrics) -> String {
    let mut body = String::new();
    cpu_gauge(
        &mut body,
        metrics,
        "pumas_cpu_active_ratio",
        "CPU core active ratio.",
        |core| core.active_ratio.clamp(0.0, 1.0),
    );
    cpu_gauge(
        &mut body,
        metrics,
        "pumas_cpu_frequency_hertz",
        "CPU core frequency in hertz.",
        |core| hertz(core.freq_mhz),
    );

    gauge(&mut body, "pumas_gpu_active_ratio", "GPU active ratio.");
    writeln!(
        body,
        "pumas_gpu_active_ratio {}",
        metrics.gpu.active_ratio.clamp(0.0, 1.0)
    )
    .unwrap();
    gauge(
        &mut body,
        "pumas_gpu_frequency_hertz",
        "GPU frequency in hertz.",
    );
    writeln!(
        body,
        "pumas_gpu_frequency_hertz {}",
        hertz(metrics.gpu.freq_mhz)
    )
    .unwrap();

    gauge(
        &mut body,
        "pumas_power_watts",
        "Sampled power in watts by domain.",
    );
    let power = &metrics.consumption;
    for (domain, watts) in [
        ("cpu", power.cpu_w),
        ("gpu", power.gpu_w),
        ("ane", power.ane_w),
        ("package", power.package_w),
    ] {
        writeln!(body, "pumas_power_watts{{domain=\"{domain}\"}} {watts}").unwrap();
    }

    let memory = &metrics.memory;
    for (name, help, ram, swap) in [
        (
            "pumas_memory_used_bytes",
            "Memory in use in bytes.",
            memory.ram_used,
            memory.swap_used,
        ),
        (
            "pumas_memory_total_bytes",
            "Total memory in bytes.",
            memory.ram_total,
            memory.swap_total,
        ),
    ] {
        gauge(&mut body, name, help);
        writeln!(
            body,
            "{name}{{kind=\"ram\"}} {ram}\n{name}{{kind=\"swap\"}} {swap}"
        )
        .unwrap();
    }

    gauge(
        &mut body,
        "pumas_thermal_pressure",
        "Current thermal pressure level (1 if active, 0 otherwise).",
    );
    let levels = [
        "nominal", "light", "moderate", "heavy", "critical", "unknown",
    ];
    let pressure = levels
        .iter()
        .copied()
        .find(|level| level.eq_ignore_ascii_case(&metrics.thermal_pressure))
        .unwrap_or("unknown");
    for level in levels {
        let active = u8::from(level == pressure);
        writeln!(body, "pumas_thermal_pressure{{level=\"{level}\"}} {active}").unwrap();
    }
    body
}

fn gauge(body: &mut String, name: &str, help: &str) {
    // All metric names, help strings and nonnumeric labels are literals, so
    // untrusted strings from JSONL never enter the exposition.
    writeln!(body, "# HELP {name} {help}\n# TYPE {name} gauge").unwrap();
}

fn cpu_gauge(
    body: &mut String,
    metrics: &Metrics,
    name: &str,
    help: &str,
    value: impl Fn(&CpuMetrics) -> f64,
) {
    let clusters_by_type = [
        ("efficiency", &metrics.e_clusters),
        ("performance", &metrics.p_clusters),
        ("super", &metrics.s_clusters),
    ];
    if clusters_by_type
        .iter()
        .all(|(_, clusters)| clusters.iter().all(|cluster| cluster.cpus.is_empty()))
    {
        return;
    }
    gauge(body, name, help);
    for (kind, clusters) in clusters_by_type {
        for (cluster, data) in clusters.iter().enumerate() {
            for core in &data.cpus {
                writeln!(
                    body,
                    "{name}{{cluster_type=\"{kind}\",cluster=\"{cluster}\",core=\"{}\"}} {}",
                    core.id,
                    value(core),
                )
                .unwrap();
            }
        }
    }
}

fn hertz(megahertz: f64) -> f64 {
    megahertz * 1_000_000.0
}
