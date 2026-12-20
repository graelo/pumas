//! The monitor entry point.
//!
//! `run` branches on `--json`: the JSON path streams metrics to stdout with no
//! UI or channel; the UI path runs the blocking collector on its own OS thread
//! and runs the iocraft frontend on `smol`.

use std::{
    io::{self, Write},
    ops::ControlFlow,
    thread,
};

use iocraft::prelude::*;
use pumas_collector::{Collector, CollectorConfig, SampleMode};
use smol::channel::{self, Receiver, Sender};

use crate::{
    Result,
    config::RunConfig,
    ui::{app_root::PumasApp, settings::StartupSettings, telemetry, theme::Theme},
};

/// Launch the monitor.
///
/// In UI mode, start the collector thread and read full JSONL samples through
/// a bounded channel. In JSONL mode, write directly to stdout.
pub fn run(args: RunConfig) -> Result<()> {
    let collector = Collector::discover(CollectorConfig {
        sample_rate_ms: args.sample_rate_ms,
    })?;

    let result = if args.json {
        let mode = if args.include_vm_stat {
            SampleMode::Full
        } else {
            SampleMode::Legacy
        };
        collector.write_jsonl(mode, io::stdout().lock())
    } else {
        run_ui(collector, args)
    };

    if let Err(err) = result {
        eprintln!("{err}");
        if err.requires_superuser() {
            eprintln!(
                "macOS requires superuser privileges to access power metrics.\n\n    sudo pumas run\n"
            );
        }
    }

    Ok(())
}

/// Run the iocraft UI: spawn the collector, render `PumasApp` fullscreen, then
/// surface the collector's result (so the sudo hint still prints when
/// powermetrics exits non-zero before any frame arrives).
fn run_ui(collector: Collector, args: RunConfig) -> Result<()> {
    install_panic_hook();

    let theme = Theme::from(&args.colors());
    let settings = StartupSettings::load(args.metrics);

    with_collector(
        move |tx| {
            collector.stream_jsonl(SampleMode::Full, |line| match tx.send_blocking(line) {
                Ok(()) => ControlFlow::Continue(()),
                Err(_) => ControlFlow::Break(()),
            })
        },
        |rx| {
            smol::block_on(
                element! {
                    PumasApp(
                        samples: Some(telemetry::from_jsonl(rx, args.history_size)),
                        settings: Some(settings),
                        theme: theme,
                    )
                }
                .fullscreen(),
            )
        },
    )
}

/// Run the blocking producer alongside the frontend. On any frontend return,
/// close the channel before joining so a bounded send cannot hold up shutdown.
fn with_collector<T: Send + 'static>(
    collect: impl FnOnce(Sender<T>) -> Result<()> + Send + 'static,
    display: impl FnOnce(Receiver<T>) -> io::Result<()>,
) -> Result<()> {
    let (tx, rx) = channel::bounded(4);
    let worker = thread::spawn(move || collect(tx));

    let display_result = display(rx.clone());
    rx.close();
    let collector_result = worker.join();

    display_result?;
    collector_result.unwrap_or(Ok(())) // the panic hook already logged a panic
}

/// Install a panic hook that appends to a log file, since the fullscreen TUI
/// swallows stderr.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = std::env::temp_dir().join("pumas-panic.log");
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(file, "{info}");
        }
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;
    use crate::error::Error as CrateError;

    #[test]
    fn closing_the_ui_releases_a_full_sample_channel() {
        for display_fails in [false, true] {
            let (full_tx, full_rx) = mpsc::channel();
            let (closed_tx, closed_rx) = mpsc::channel();
            let mut retained_rx = None;

            let result = with_collector(
                move |tx| {
                    for _ in 0..tx.capacity().unwrap() {
                        tx.try_send(()).unwrap();
                    }
                    full_tx.send(()).unwrap();
                    closed_tx.send(tx.send_blocking(()).is_err()).unwrap();
                    Ok(())
                },
                |rx| {
                    full_rx.recv_timeout(Duration::from_secs(5)).unwrap();
                    retained_rx = Some(rx);
                    if display_fails {
                        Err(io::Error::other("terminal failure"))
                    } else {
                        Ok(())
                    }
                },
            );

            assert!(retained_rx.unwrap().is_closed());
            assert!(closed_rx.try_recv().unwrap());
            if display_fails {
                assert!(
                    matches!(result, Err(CrateError::Io { source }) if source.to_string() == "terminal failure")
                );
            } else {
                result.unwrap();
            }
        }
    }

    #[test]
    fn collector_startup_error_reaches_the_monitor() {
        let result = with_collector(
            |_: Sender<()>| Err(CrateError::PowermetricsStdout),
            |rx| {
                assert!(rx.recv_blocking().is_err());
                Ok(())
            },
        );
        assert!(matches!(result, Err(CrateError::PowermetricsStdout)));
    }
}
