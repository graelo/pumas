//! Configuration.

mod metrics;

pub(crate) use metrics::MetricGroup;
pub use metrics::MetricSelection;
use metrics::MetricSelectionParser;

use clap::{Parser, Subcommand};
use clap_complete::Shell;
use pumas_collector::CollectorConfig;

/// Power usage monitor for Apple Silicon.
#[derive(Debug, Parser)]
#[clap(author, about, version)]
#[clap(propagate_version = true)]
pub struct Config {
    /// Selection of commands.
    #[command(subcommand)]
    pub command: Command,
}

/// Indicate whether to run or generate completions.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the power usage monitor.
    Run {
        /// Configuration
        #[command(flatten)]
        args: RunConfig,
    },

    /// Print a shell completion script to stdout.
    GenerateCompletion {
        /// Shell for which you want completion.
        #[arg(value_enum, value_parser = clap::value_parser!(Shell))]
        shell: Shell,
    },
}

/// UI configuration.
#[derive(Debug, clap::Args)]
pub struct RunConfig {
    /// Update rate (milliseconds): min: 100
    ///
    /// PowerMetrics samples at this rate.
    #[arg(short='i', long="sample-rate", default_value_t = CollectorConfig::DEFAULT_SAMPLE_RATE_MS,
        value_parser = clap::value_parser!(u16).range(i64::from(CollectorConfig::MIN_SAMPLE_RATE_MS)..))]
    pub sample_rate_ms: u16,

    /// History buffer size.
    ///
    /// Number of recent samples to keep in history for each metric in the UI.
    #[arg(long, default_value = "128")]
    pub history_size: usize,

    /// ASCII code for labels, max: 255, default: green.
    #[arg(long, default_value = "2")]
    pub accent_color: u8,

    /// ASCII code, max=255, default: green.
    #[arg(long, default_value = "2")]
    pub gauge_fg_color: u8,

    /// ASCII code, max=255, default: white.
    #[arg(long, default_value = "7")]
    pub gauge_bg_color: u8,

    /// ASCII code, max=255, default: blue.
    #[arg(long, default_value = "4")]
    pub history_fg_color: u8,

    /// ASCII code, max=255, default: white.
    #[arg(long, default_value = "7")]
    pub history_bg_color: u8,

    /// Display a comma-separated list of metric groups, or all.
    ///
    /// Overrides the saved selection for this run. If neither is set, show all.
    #[arg(long, value_name = "GROUPS", value_parser = MetricSelectionParser, conflicts_with = "json")]
    pub metrics: Option<MetricSelection>,

    /// Print metrics to stdout as JSON Lines instead of running the UI.
    #[arg(long, visible_alias = "jsonl")]
    pub json: bool,

    /// Include VM statistics in JSONL output when available.
    #[arg(long, requires = "json")]
    pub include_vm_stat: bool,
}

impl RunConfig {
    /// Return colors.
    pub fn colors(&self) -> UiColors {
        UiColors {
            accent: self.accent_color,
            gauge_fg: self.gauge_fg_color,
            gauge_bg: self.gauge_bg_color,
            history_fg: self.history_fg_color,
            history_bg: self.history_bg_color,
        }
    }
}

/// Hold color configuration.
#[derive(Debug)]
pub struct UiColors {
    /// Accent color: ASCII code in 0~255.
    pub accent: u8,
    /// Gauge foreground color: ASCII code in 0~255.
    pub gauge_fg: u8,
    /// Gauge background color: ASCII code in 0~255.
    pub gauge_bg: u8,
    /// History foreground color: ASCII code in 0~255.
    pub history_fg: u8,
    /// History background color: ASCII code in 0~255.
    pub history_bg: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metric_selection_accepts_named_groups_and_rejects_bad_lists() {
        let run = |options: &[&str]| {
            let config = Config::try_parse_from(
                ["pumas", "run"].into_iter().chain(options.iter().copied()),
            )?;
            let Command::Run { args } = config.command else {
                panic!("expected run")
            };
            Ok::<_, clap::Error>(args.metrics)
        };
        assert_eq!(run(&[]).unwrap(), None);
        assert_eq!(
            run(&["--metrics", "memory,cpu"])
                .unwrap()
                .unwrap()
                .to_string(),
            "cpu,memory"
        );
        assert_eq!(
            run(&["--metrics=all"]).unwrap(),
            Some(MetricSelection::default())
        );

        for invalid in [
            "",
            ",",
            "cpu,",
            ",cpu",
            "cpu,,memory",
            "watts",
            "cpu,all",
            "all,soc",
        ] {
            let error = run(&["--metrics", invalid]).unwrap_err();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "{invalid:?}"
            );
        }
        for flag in ["--json", "--jsonl"] {
            let error = run(&[flag, "--metrics", "all"]).unwrap_err();
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
    }

    #[test]
    fn metric_group_candidates_are_in_help_and_completions() {
        use clap::CommandFactory as _;

        let mut command = Config::command();
        let help = command
            .find_subcommand_mut("run")
            .unwrap()
            .render_long_help()
            .to_string();
        let mut script = Vec::new();
        clap_complete::generate(Shell::Bash, &mut command, "pumas", &mut script);
        let completions = String::from_utf8(script).unwrap();
        let groups = "all cpu gpu-ane package memory thermals soc";
        assert!(help.contains(&groups.replace(' ', ", ")), "{help}");
        assert!(completions.contains(groups), "{completions}");
    }

    #[test]
    fn json_and_jsonl_select_the_same_output_modes() {
        for flag in ["--json", "--jsonl"] {
            for full in [false, true] {
                let mut argv = vec!["pumas", "run", flag];
                if full {
                    argv.push("--include-vm-stat");
                }
                let cfg = Config::try_parse_from(argv).unwrap();
                let Command::Run { args } = cfg.command else {
                    panic!("expected run");
                };
                assert!(args.json);
                assert_eq!(args.include_vm_stat, full);
            }
        }
        let error = Config::try_parse_from(["pumas", "run", "--include-vm-stat"]).unwrap_err();
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }
}
