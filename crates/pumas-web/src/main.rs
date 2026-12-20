//! Standalone web dashboard. Only the JSONL producer needs privileges.

mod http;
mod input;

use std::{io, net::SocketAddr, process::ExitCode, thread, time::Duration};

use clap::Parser;
use tokio::{
    net::TcpListener,
    runtime::Builder,
    sync::{oneshot, watch},
};

#[derive(Debug, Parser)]
#[command(version, about = "Display Pumas JSON Lines from stdin in a browser")]
struct Config {
    /// HTTP listen address (IP:port).
    #[arg(long, default_value = "127.0.0.1:9810")]
    listen: SocketAddr,

    /// Maximum age of the last valid sample, in seconds.
    #[arg(long, value_name = "SECONDS", default_value_t = 5, value_parser = clap::value_parser!(u64).range(1..))]
    stale_after: u64,
}

async fn run(config: Config) -> io::Result<()> {
    let listener = TcpListener::bind(config.listen).await.map_err(|error| {
        io::Error::other(format!("could not listen on {}: {error}", config.listen))
    })?;
    let address = listener.local_addr()?;
    let (publish, latest) = watch::channel(None);
    let (done, finished) = oneshot::channel();

    // A blocking OS thread keeps stdin independent of the runtime. Returning
    // on EOF drops the runtime and all connections, even SSE readers that
    // never close. No subprocesses are owned by this binary.
    eprintln!("Listening on http://{address}");
    thread::Builder::new()
        .name("web-stdin".into())
        .spawn(move || {
            let _ = done.send(input::ingest(io::stdin().lock(), &publish));
        })?;

    let router = http::router(address, Duration::from_secs(config.stale_after), latest);
    // Race the reader against the server using only the two futures we own.
    use futures_util::future::{Either, select};
    let serve = std::future::IntoFuture::into_future(axum::serve(listener, router));
    match select(Box::pin(serve), finished).await {
        Either::Left((result, _)) => result,
        Either::Right((result, _)) => result
            .map_err(|_| io::Error::other("stdin worker ended unexpectedly"))?
            .map_err(|error| io::Error::other(format!("could not read JSONL from stdin: {error}"))),
    }
}

fn main() -> ExitCode {
    match Builder::new_current_thread()
        .enable_all()
        .build()
        .and_then(|runtime| runtime.block_on(run(Config::parse())))
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pumas-web: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_defaults_and_validation() {
        let config = Config::try_parse_from(["pumas-web"]).unwrap();
        assert_eq!(config.listen, "127.0.0.1:9810".parse().unwrap());
        assert_eq!(config.stale_after, 5);
        let explicit =
            Config::try_parse_from(["pumas-web", "--listen", "[::1]:1234", "--stale-after", "10"])
                .unwrap();
        assert_eq!(explicit.listen, "[::1]:1234".parse().unwrap());
        assert_eq!(explicit.stale_after, 10);
        for (flag, value) in [("--listen", "unbound"), ("--stale-after", "0")] {
            assert!(Config::try_parse_from(["pumas-web", flag, value]).is_err());
        }
    }
}
