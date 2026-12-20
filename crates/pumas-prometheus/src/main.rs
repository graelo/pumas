//! Standalone Prometheus exporter. Only the JSONL producer needs privileges.

mod http;
mod input;
mod metrics;

use std::{
    io,
    net::SocketAddr,
    process::ExitCode,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

use clap::Parser;
use tiny_http::Server;

use http::Latest;

#[derive(Debug, Parser)]
#[command(
    version,
    about = "Serve Pumas JSON Lines from stdin as Prometheus metrics"
)]
struct Config {
    /// HTTP listen address (IP:port).
    #[arg(long, default_value = "127.0.0.1:9811")]
    listen: SocketAddr,

    /// Maximum age of the last valid sample, in seconds.
    #[arg(long, value_name = "SECONDS", default_value_t = 5, value_parser = clap::value_parser!(u64).range(1..))]
    stale_after: u64,
}

fn run(config: Config) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let server = Server::http(config.listen)?;
    let address = server.server_addr();
    let latest = Arc::new(Latest::default());
    let serving = Arc::clone(&latest);
    let stale_after = Duration::from_secs(config.stale_after);

    // Either worker ending stops the binary. In particular, EOF must not wait
    // for a scraper to finish reading, nor an HTTP failure for stdin to close.
    // The workers own no subprocesses; exiting closes their sockets and stdin.
    let (done, finished) = mpsc::channel();
    let http_done = done.clone();
    thread::Builder::new()
        .name("prometheus-http".into())
        .spawn(move || {
            let result = http::serve(server, &serving, stale_after)
                .map_err(|error| format!("HTTP server: {error}"));
            let _ = http_done.send(result);
        })?;
    thread::Builder::new()
        .name("prometheus-stdin".into())
        .spawn(move || {
            let result = input::ingest(io::stdin().lock(), &latest)
                .map_err(|error| format!("could not read JSONL from stdin: {error}"));
            let _ = done.send(result);
        })?;

    eprintln!("Listening on http://{address}/metrics");
    finished.recv()??;
    Ok(())
}

fn main() -> ExitCode {
    match run(Config::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pumas-prometheus: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_defaults_and_validation() {
        let defaults = Config::try_parse_from(["pumas-prometheus"]).unwrap();
        assert_eq!(defaults.listen, "127.0.0.1:9811".parse().unwrap());
        assert_eq!(defaults.stale_after, 5);
        let explicit = Config::try_parse_from([
            "pumas-prometheus",
            "--listen",
            "[::1]:1234",
            "--stale-after",
            "10",
        ])
        .unwrap();
        assert_eq!(explicit.listen, "[::1]:1234".parse().unwrap());
        assert_eq!(explicit.stale_after, 10);
        for (flag, value) in [("--listen", "unbound"), ("--stale-after", "0")] {
            assert!(Config::try_parse_from(["pumas-prometheus", flag, value]).is_err());
        }
    }
}
