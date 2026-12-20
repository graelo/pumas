//! Serve an immutable snapshot, independently of the stdin reader.

use std::{
    io::{self, Cursor},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

const EXPOSITION_TYPE: &str = "text/plain; version=0.0.4; charset=utf-8";
const PLAIN_TYPE: &str = "text/plain; charset=utf-8";

struct Snapshot {
    body: Arc<[u8]>,
    received: Instant,
}

#[derive(Default)]
pub(crate) struct Latest(Mutex<Option<Snapshot>>);

impl Latest {
    pub(crate) fn replace(&self, body: String, received: Instant) {
        let snapshot = Snapshot {
            body: Arc::from(body.into_bytes()),
            received,
        };
        *self.0.lock().unwrap() = Some(snapshot);
    }

    fn fresh(&self, stale_after: Duration) -> Result<Arc<[u8]>, &'static str> {
        match self.0.lock().unwrap().as_ref() {
            None => Err("No valid sample received yet\n"),
            Some(snapshot) if snapshot.received.elapsed() >= stale_after => {
                Err("Latest sample is stale\n")
            }
            Some(snapshot) => Ok(Arc::clone(&snapshot.body)),
        }
    }
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("HTTP headers use ASCII literals")
}

fn response(
    request: &Request,
    latest: &Latest,
    stale_after: Duration,
) -> Response<Cursor<Arc<[u8]>>> {
    let path = request.url().split('?').next().unwrap();
    let (status, content_type, body) = if path != "/metrics" {
        (404, PLAIN_TYPE, Arc::from(&b"Not found\n"[..]))
    } else if request.method() != &Method::Get {
        (405, PLAIN_TYPE, Arc::from(&b"Only GET is supported\n"[..]))
    } else {
        match latest.fresh(stale_after) {
            Ok(body) => (200, EXPOSITION_TYPE, body),
            Err(message) => (503, PLAIN_TYPE, Arc::from(message.as_bytes())),
        }
    };
    let mut headers = vec![
        header("Content-Type", content_type),
        header("Cache-Control", "no-store"),
    ];
    if status == 405 {
        headers.push(header("Allow", "GET"));
    }
    let size = body.len();
    Response::new(
        StatusCode(status),
        headers,
        Cursor::new(body),
        Some(size),
        None,
    )
}

pub(crate) fn serve(server: Server, latest: &Latest, stale_after: Duration) -> io::Result<()> {
    loop {
        let request = server.recv()?;
        let response = response(&request, latest, stale_after);
        if let Err(error) = request.respond(response) {
            eprintln!("could not send scrape response: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freshness_uses_only_the_latest_samples_receipt() {
        let latest = Latest::default();
        let limit = Duration::from_secs(5);
        assert!(latest.fresh(limit).is_err());
        latest.replace("first sample".into(), Instant::now());
        assert_eq!(&*latest.fresh(limit).unwrap(), b"first sample");
        latest.replace("old sample".into(), Instant::now() - limit);
        assert!(latest.fresh(limit).unwrap_err().contains("stale"));
        latest.replace("new sample".into(), Instant::now());
        assert_eq!(&*latest.fresh(limit).unwrap(), b"new sample");
    }
}
