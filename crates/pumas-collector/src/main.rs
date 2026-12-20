//! Standalone full JSONL exporter without the terminal UI.

use std::{env, io, process::ExitCode};

use pumas_collector::{Collector, CollectorConfig, SampleMode};

const HELP: &str = "\
Stream Apple Silicon metrics as JSON Lines, including VM statistics when available.

Usage: pumas-collector [OPTIONS]

Options:
  -i, --sample-rate <MS>  Sampling interval in milliseconds (minimum: 100, default: 1000)
  -h, --help              Print help
  -V, --version           Print version

Sampling requires root privileges: sudo pumas-collector";

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Stream(u16),
    Help,
    Version,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Action, String> {
    let mut args = args.into_iter();
    let mut rate = None;
    while let Some(arg) = args.next() {
        let value = match arg.as_str() {
            "-h" | "--help" => return Ok(Action::Help),
            "-V" | "--version" => return Ok(Action::Version),
            "-i" | "--sample-rate" => args
                .next()
                .ok_or("--sample-rate requires a value in milliseconds")?,
            _ => match arg.strip_prefix("--sample-rate=") {
                Some(value) => value.to_owned(),
                None => return Err(format!("unknown argument: {arg}")),
            },
        };
        if rate.is_some() {
            return Err("--sample-rate can only be specified once".into());
        }
        rate = Some(
            value
                .parse::<u16>()
                .ok()
                .filter(|&value| value >= CollectorConfig::MIN_SAMPLE_RATE_MS)
                .ok_or_else(|| {
                    format!(
                        "invalid sample rate {value:?}: expected {} to {} milliseconds",
                        CollectorConfig::MIN_SAMPLE_RATE_MS,
                        u16::MAX
                    )
                })?,
        );
    }
    Ok(Action::Stream(
        rate.unwrap_or(CollectorConfig::DEFAULT_SAMPLE_RATE_MS),
    ))
}

fn main() -> ExitCode {
    let sample_rate_ms = match parse_args(env::args().skip(1)) {
        Ok(Action::Help) => {
            println!("{HELP}");
            return ExitCode::SUCCESS;
        }
        Ok(Action::Version) => {
            println!("pumas-collector {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Ok(Action::Stream(rate)) => rate,
        Err(error) => {
            eprintln!("{error}\n\nSee pumas-collector --help.");
            return ExitCode::from(2);
        }
    };
    match Collector::discover(CollectorConfig { sample_rate_ms })
        .and_then(|collector| collector.write_jsonl(SampleMode::Full, io::stdout().lock()))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            if error.requires_superuser() {
                eprintln!(
                    "macOS requires superuser privileges to access power metrics.\n\n    sudo pumas-collector"
                );
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Action, String> {
        parse_args(args.iter().map(|arg| (*arg).into()))
    }

    #[test]
    fn sample_rate_defaults_and_validates() {
        assert_eq!(parse(&[]), Ok(Action::Stream(1000)));
        assert_eq!(parse(&["-i", "100"]), Ok(Action::Stream(100)));
        assert_eq!(parse(&["--sample-rate=250"]), Ok(Action::Stream(250)));
        assert!(parse(&["--sample-rate", "99"]).is_err());
        assert!(parse(&["--sample-rate", "65536"]).is_err());
        assert!(parse(&["--sample-rate"]).is_err());
        assert!(parse(&["--sample-rate=250", "-i", "100"]).is_err());
    }

    #[test]
    fn help_and_version_need_no_sample_rate() {
        assert_eq!(parse(&["--help"]), Ok(Action::Help));
        assert_eq!(parse(&["-V"]), Ok(Action::Version));
        assert!(parse(&["--history-size"]).is_err());
    }
}
