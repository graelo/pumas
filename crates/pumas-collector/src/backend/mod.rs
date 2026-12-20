//! Blocking sampling and JSONL delivery.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    ops::ControlFlow,
    process::{self, Stdio},
};

use crate::{
    Result, Sample, SocInfo, VmStats,
    error::Error as CrateError,
    metrics::Metrics,
    modules::{powermetrics, sysinfo},
};

/// Sampling configuration for a collector session.
pub struct CollectorConfig {
    /// Sampling interval in milliseconds.
    pub sample_rate_ms: u16,
}

impl CollectorConfig {
    /// Default sampling interval in milliseconds.
    pub const DEFAULT_SAMPLE_RATE_MS: u16 = 1000;
    /// Minimum sampling interval accepted by the command-line programs.
    pub const MIN_SAMPLE_RATE_MS: u16 = 100;
}

impl Default for CollectorConfig {
    fn default() -> Self {
        Self {
            sample_rate_ms: Self::DEFAULT_SAMPLE_RATE_MS,
        }
    }
}

/// Controls which measurements the JSONL stream includes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SampleMode {
    /// Original `pumas run --json` output, without detailed VM statistics.
    #[default]
    Legacy,
    /// Include the numeric VM statistics used for RAM accounting, when available.
    Full,
}

/// Collects measurements from the current Apple Silicon Mac.
pub struct Collector {
    config: CollectorConfig,
    soc: SocInfo,
}

impl Collector {
    /// Discover the machine before starting a sampling session.
    pub fn discover(config: CollectorConfig) -> Result<Self> {
        Ok(Self {
            config,
            soc: SocInfo::new()?,
        })
    }

    /// Deliver one complete JSONL line (including the newline) per sample on
    /// the calling thread. Returning `Break` stops and reaps `powermetrics`.
    pub fn stream_jsonl(
        self,
        mode: SampleMode,
        mut sink: impl FnMut(String) -> ControlFlow<()>,
    ) -> Result<()> {
        stream(self.config.sample_rate_ms, |metrics, vm_stat| {
            let vm_stat = match mode {
                SampleMode::Legacy => None,
                SampleMode::Full => vm_stat,
            };
            sink(
                Sample {
                    soc: self.soc.clone(),
                    metrics,
                    vm_stat,
                }
                .to_jsonl(),
            )
        })
    }

    /// Forward JSONL to a writer without running a frontend.
    ///
    /// Closing a downstream pipe is treated as a normal end of the stream.
    pub fn write_jsonl(self, mode: SampleMode, mut output: impl Write) -> Result<()> {
        let mut write_error = None;
        self.stream_jsonl(mode, |line| match output.write_all(line.as_bytes()) {
            Ok(()) => ControlFlow::Continue(()),
            Err(error) => {
                write_error = Some(error);
                ControlFlow::Break(())
            }
        })?;
        match write_error {
            Some(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error.into()),
            _ => Ok(()),
        }
    }
}

/// Invoke the callback for each completed sample and its optional VM reading.
///
/// Powermetrics outputs plist messages; we fix them up and parse, then merge in
/// the sysinfo CPU/memory data (more accurate per-core usage on M2).
fn stream<F>(sample_rate_ms: u16, mut on_sample: F) -> Result<()>
where
    F: FnMut(Metrics, Option<VmStats>) -> ControlFlow<()>,
{
    let sample_rate_ms = sample_rate_ms.to_string();

    let binary = "/usr/bin/powermetrics";
    let args = vec![
        "--sample-rate",
        sample_rate_ms.as_str(),
        "--samplers",
        "cpu_power,gpu_power,thermal",
        "-f",
        "plist",
    ];

    let mut cmd = process::Command::new(binary)
        .args(&args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(CrateError::PowermetricsSpawn)?;

    let stdout = cmd.stdout.as_mut().ok_or(CrateError::PowermetricsStdout)?;
    let stdout_reader = BufReader::new(stdout);
    let stdout_lines = stdout_reader.lines();

    let mut buffer = powermetrics::Buffer::new();
    let mut system_state = sysinfo::SystemState::new();

    for line in stdout_lines.map_while(std::result::Result::<String, std::io::Error>::ok) {
        if line != "</plist>" {
            buffer.append_line(line);
        } else {
            buffer.append_last_line(line);
            let text = buffer.finalize();

            let power_metrics = match Metrics::from_bytes(text.as_bytes()) {
                Ok(metrics) => metrics,
                Err(err) => {
                    eprintln!("{err}");
                    cmd.kill().map_err(CrateError::PowermetricsKill)?;
                    break;
                }
            };

            let (sysinfo_metrics, vm_stat) = system_state.latest_metrics();

            let metrics = match power_metrics.merge_sysinfo_metrics(sysinfo_metrics) {
                Ok(metrics) => metrics,
                Err(err) => {
                    eprintln!("{err}");
                    cmd.kill().map_err(CrateError::PowermetricsKill)?;
                    break;
                }
            };

            if on_sample(metrics, vm_stat).is_break() {
                cmd.kill().map_err(CrateError::PowermetricsKill)?;
                break;
            }
        }
    }

    let status = cmd.wait()?;
    if !status.success() && status.code().is_some() {
        let mut err_msg = String::new();
        if let Some(mut stderr) = cmd.stderr.take() {
            stderr.read_to_string(&mut err_msg).ok();
        }
        return Err(CrateError::PowermetricsNonZeroExit(
            status,
            err_msg.trim().to_string(),
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_sample() -> Sample {
        Sample {
            soc: SocInfo {
                cpu_brand_name: "Apple M1".into(),
                num_cpu_cores: 8,
                num_efficiency_cores: 4,
                num_performance_cores: 4,
                num_gpu_cores: 8,
                max_cpu_w: 20.0,
                max_gpu_w: 20.0,
                max_ane_w: 8.0,
                max_package_w: 48.0,
            },
            metrics: Metrics::from_bytes(include_bytes!(
                "../../tests/data/powermetrics-output-m1.xml"
            ))
            .expect("parse M1 fixture"),
            vm_stat: None,
        }
    }

    #[test]
    fn legacy_jsonl_matches_golden() {
        let actual = test_sample().to_jsonl();
        let expected = include_str!("../../tests/snapshots/json_export_m1.golden");
        assert_eq!(actual, format!("{}\n", expected.trim_end_matches('\n')));
        assert!(Sample::from_jsonl(&actual).unwrap().vm_stat.is_none());
    }

    #[test]
    fn full_jsonl_round_trips_numeric_vm_statistics() {
        let mut sample = test_sample();
        sample.vm_stat = Some(VmStats {
            page_size: 16384,
            pages_compressed: 23,
            pages_wired: 45,
            ..VmStats::default()
        });
        let jsonl = sample.to_jsonl();
        assert_eq!(jsonl.lines().count(), 1);
        let decoded = Sample::from_jsonl(&jsonl).unwrap();
        assert_eq!(decoded.soc.cpu_brand_name, "Apple M1");
        assert_eq!(
            decoded.metrics.consumption.package_w,
            sample.metrics.consumption.package_w
        );
        let vm = decoded.vm_stat.unwrap();
        assert_eq!(vm.page_size, 16384);
        assert_eq!(vm.pages_compressed, 23);
        assert_eq!(vm.pages_wired, 45);
    }
}
