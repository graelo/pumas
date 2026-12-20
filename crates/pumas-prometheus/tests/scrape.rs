//! Test the binary over a real stdin pipe and HTTP socket, without sudo.

use std::{
    fs::File,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

use pumas_collector::Sample;

const TIMEOUT: Duration = Duration::from_secs(5);
const FULL: &str = include_str!("fixtures/full.jsonl");
const EXPECTED: &str = include_str!("fixtures/full.prom");

struct Exporter {
    child: Child,
    address: SocketAddr,
    diagnostics: Receiver<String>,
}

impl Exporter {
    fn start(stale_after: u64) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pumas-prometheus"))
            .args(["--listen", "127.0.0.1:0", "--stale-after"])
            .arg(stale_after.to_string())
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stderr = child.stderr.take().unwrap();
        let (tx, diagnostics) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut instance = Self {
            child,
            address: ([127, 0, 0, 1], 0).into(),
            diagnostics,
        };
        let startup = instance.diagnostic();
        instance.address = startup
            .strip_prefix("Listening on http://")
            .and_then(|line| line.strip_suffix("/metrics"))
            .unwrap_or_else(|| panic!("unexpected startup message: {startup}"))
            .parse()
            .unwrap();
        assert_ne!(instance.address.port(), 0);
        instance
    }

    fn send(&mut self, record: impl AsRef<[u8]>) {
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(record.as_ref())
            .unwrap();
    }

    fn diagnostic(&self) -> String {
        self.diagnostics
            .recv_timeout(TIMEOUT)
            .expect("exporter diagnostic")
    }

    fn request(&self, method: &str, path: &str) -> String {
        let mut tcp = TcpStream::connect_timeout(&self.address, TIMEOUT).unwrap();
        tcp.set_read_timeout(Some(TIMEOUT)).unwrap();
        tcp.set_write_timeout(Some(TIMEOUT)).unwrap();
        write!(tcp, "{method} {path} HTTP/1.0\r\nConnection: close\r\n\r\n").unwrap();
        let mut response = String::new();
        tcp.read_to_string(&mut response).unwrap();
        response
    }

    fn wait_for(&self, matches: impl Fn(&str) -> bool) -> String {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let response = self.request("GET", "/metrics");
            if matches(&response) {
                return response;
            }
            assert!(Instant::now() < deadline, "unexpected scrape: {response}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn finish(mut self) {
        drop(self.child.stdin.take());
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "EOF: {status}");
                return;
            }
            assert!(Instant::now() < deadline, "exporter did not exit after EOF");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Exporter {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn body(response: &str) -> &str {
    response.split_once("\r\n\r\n").unwrap().1
}

#[test]
fn scrapes_the_latest_full_or_legacy_record_and_replaces_series() {
    let mut exporter = Exporter::start(30);
    let waiting = exporter.request("GET", "/metrics");
    assert!(waiting.starts_with("HTTP/1.0 503"));
    assert_eq!(body(&waiting), "No valid sample received yet\n");
    assert!(exporter.request("GET", "/").starts_with("HTTP/1.0 404"));
    let post = exporter.request("POST", "/metrics");
    assert!(post.starts_with("HTTP/1.0 405"));
    assert!(post.to_ascii_lowercase().contains("\r\nallow: get\r\n"));

    exporter.send(FULL);
    let full = exporter.wait_for(|response| response.starts_with("HTTP/1.0 200"));
    assert!(
        full.to_ascii_lowercase()
            .contains("\r\ncontent-type: text/plain; version=0.0.4; charset=utf-8\r\n")
    );
    assert_eq!(body(&full), EXPECTED);

    let mut sample = Sample::from_jsonl(FULL).unwrap();
    sample.vm_stat = None;
    // The full record and its legacy counterpart yield the same metric set.
    assert!(!sample.to_jsonl().contains("vm_stat"));
    exporter.send(sample.to_jsonl());
    exporter.send(b"{malformed}\n");
    assert!(exporter.diagnostic().contains("line 3"));
    assert_eq!(body(&exporter.request("GET", "/metrics")), EXPECTED);

    sample.metrics.p_clusters.truncate(1);
    sample.metrics.thermal_pressure = "Unrecognized future pressure".into();
    exporter.send(sample.to_jsonl());
    let latest = exporter.wait_for(|r| r.contains("level=\"unknown\"} 1"));
    assert!(!latest.contains("Unrecognized future pressure"));
    assert!(latest.contains("level=\"nominal\"} 0"));
    assert!(latest.contains("core=\"4\""));
    assert!(!latest.contains("core=\"8\""));
    exporter.finish();
}

#[test]
fn exits_with_an_error_when_stdin_cannot_be_read() {
    // Opening the directory works on macOS, but it cannot be read as a byte stream.
    let directory = File::open(".").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_pumas-prometheus"))
        .args(["--listen", "127.0.0.1:0"])
        .stdin(Stdio::from(directory))
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("could not read JSONL from stdin"));
}

#[test]
fn rejects_oversized_input_and_does_not_refresh_on_bad_records() {
    let mut exporter = Exporter::start(1);
    exporter.send(vec![b'x'; 1024 * 1024 + 128]);
    exporter.send(b"\n");
    assert!(
        exporter
            .diagnostic()
            .contains("oversized JSONL record on line 1")
    );
    exporter.send(FULL);
    exporter.wait_for(|response| response.starts_with("HTTP/1.0 200"));

    let stale = exporter.wait_for(|response| response.starts_with("HTTP/1.0 503"));
    assert_eq!(body(&stale), "Latest sample is stale\n");
    exporter.send(b"\xff\n");
    assert!(
        exporter
            .diagnostic()
            .contains("invalid Pumas JSONL record on line 3")
    );
    assert_eq!(body(&exporter.request("GET", "/metrics")), body(&stale));
    exporter.send(FULL);
    assert_eq!(
        body(&exporter.wait_for(|response| response.starts_with("HTTP/1.0 200"))),
        EXPECTED
    );
    exporter.finish();
}
